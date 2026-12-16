//! "OpenMDAO analysis tools" group of the Tools tab: OpenAeroStruct and the other Python
//! analysis tools of `acd_mdo.analysis`.
//!
//! Everything is driven by the engine's JSON (`python -m acd_mdo --tools`, and the stdin
//! protocol `{"tool", "project"}`), so a tool registered on the Python side appears here with
//! no Rust change. Listing and runs use their own threads and are drained with `try_recv`
//! each frame; the UI never blocks. Results are rendered generically: sections of key/value
//! rows (units follow the key suffix and the user's unit switch), tables for grids, warnings.
//! A `suggest` block (`{"aero.k1": 0.05, ...}`) can be copied into the project, but only for
//! keys that already exist in the project model.

use crate::{help, Ctx};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use acd_mdo::{EngineConfig, ToolInfo};
use eframe::egui::{self, Color32, RichText};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const GREEN: Color32 = Color32::from_rgb(70, 170, 90);
const RED: Color32 = Color32::from_rgb(225, 87, 89);
const AMBER: Color32 = Color32::from_rgb(230, 170, 60);
const GRAY: Color32 = Color32::from_rgb(120, 120, 120);

// ---------------------------------------------------------------------------------------
// Pure logic: formatting a result generically

#[derive(Clone, Copy, Debug, PartialEq)]
enum Unit {
    Dim(Dim),
    Deg,
    MPa,
    KW,
    Sec,
}

/// The unit a key's value is in, from its name (`tip_deflection_m`, `mass_kg`, `altitude`).
fn unit_of(key: &str) -> Option<Unit> {
    let k = key.rsplit('.').next().unwrap_or(key).to_lowercase();
    for (suf, u) in [
        ("_m2", Unit::Dim(Dim::Area)),
        ("_kg", Unit::Dim(Dim::Mass)),
        ("_mps", Unit::Dim(Dim::Speed)),
        ("_ms", Unit::Dim(Dim::Speed)),
        ("_m_s", Unit::Dim(Dim::Speed)),
        ("_m", Unit::Dim(Dim::Length)),
        ("_n", Unit::Dim(Dim::Force)),
        ("_deg", Unit::Deg),
        ("_pa", Unit::MPa),
        ("_kw", Unit::KW),
        ("_w", Unit::KW),
        ("_s", Unit::Sec),
    ] {
        if k.ends_with(suf) {
            return Some(u);
        }
    }
    match k.as_str() {
        "altitude" | "span" | "chord" | "root_chord" | "tip_chord" | "mac" => {
            Some(Unit::Dim(Dim::Length))
        }
        "wing_area" => Some(Unit::Dim(Dim::Area)),
        _ => None,
    }
}

fn label_of(key: &str) -> String {
    let k = key.rsplit('.').next().unwrap_or(key);
    let low = k.to_lowercase();
    let base = unit_of(k)
        .and_then(|_| {
            [
                "_m2", "_kg", "_mps", "_ms", "_m_s", "_m", "_n", "_deg", "_pa", "_kw", "_w", "_s",
            ]
            .iter()
            .find(|s| low.ends_with(*s))
            .map(|s| &k[..k.len() - s.len()])
        })
        .unwrap_or(k);
    base.replace('_', " ")
}

fn plain(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let a = x.abs();
    if !(1e-3..1e6).contains(&a) {
        return format!("{x:.3e}");
    }
    let dec = (3.0 - a.log10().floor()).clamp(0.0, 6.0) as usize;
    format!("{x:.dec$}")
}

/// A number with its unit, converted to the user's unit system.
fn fmt_num(key: &str, x: f64, units: UnitSystem) -> String {
    if !x.is_finite() {
        return "n/a".into();
    }
    match unit_of(key) {
        Some(Unit::Dim(d)) => {
            let (v, u) = units.show(d, x);
            format!("{} {u}", plain(v))
        }
        Some(Unit::Deg) => format!("{} deg", plain(x)),
        Some(Unit::MPa) => format!("{} MPa", plain(x / 1e6)),
        Some(Unit::KW) => format!("{} kW", plain(x / 1e3)),
        Some(Unit::Sec) => format!("{} s", plain(x)),
        None => plain(x),
    }
}

fn is_num_array(v: &Value) -> bool {
    v.as_array()
        .is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_number))
}

#[derive(Debug, Default, PartialEq)]
pub struct Table {
    pub title: String,
    pub cols: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<(String, String)>,
    pub tables: Vec<Table>,
}

#[derive(Debug, Default, PartialEq)]
pub struct View {
    /// Package versions and other one-line facts.
    pub header: Vec<String>,
    pub warnings: Vec<String>,
    pub sections: Vec<Section>,
    pub suggest: Vec<(String, Option<f64>)>,
}

fn scalar(key: &str, v: &Value, units: UnitSystem) -> Option<String> {
    match v {
        Value::Number(n) => Some(fmt_num(key, n.as_f64()?, units)),
        Value::Bool(b) => Some(if *b { "yes" } else { "no" }.into()),
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// Flatten `v` below `prefix` into rows (short numeric arrays inline) and tables
/// (equal-length numeric arrays side by side; arrays of objects row by row).
fn fill(sec: &mut Section, prefix: &str, v: &Value, units: UnitSystem) {
    match v {
        Value::Object(m) => {
            let arrays: Vec<(&String, &Vec<Value>)> = m
                .iter()
                .filter(|(_, x)| is_num_array(x))
                .filter_map(|(k, x)| Some((k, x.as_array()?)))
                .collect();
            let n = arrays.first().map_or(0, |a| a.1.len());
            let grid =
                n > 1 && (arrays.len() >= 2 || n > 6) && arrays.iter().all(|a| a.1.len() == n);
            if grid {
                let cols: Vec<String> = arrays.iter().map(|(k, _)| col_name(k, units)).collect();
                let rows = (0..n)
                    .map(|i| {
                        arrays
                            .iter()
                            .map(|(k, a)| fmt_num(k, a[i].as_f64().unwrap_or(f64::NAN), units))
                            .collect()
                    })
                    .collect();
                sec.tables.push(Table {
                    title: if prefix.is_empty() {
                        sec.title.clone()
                    } else {
                        label_of(prefix)
                    },
                    cols,
                    rows,
                });
            }
            for (k, x) in m {
                if grid && is_num_array(x) {
                    continue;
                }
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                fill(sec, &key, x, units);
            }
        }
        Value::Array(a) if !a.is_empty() && a.iter().all(Value::is_object) => {
            let cols: Vec<String> = a[0]
                .as_object()
                .map(|m| {
                    m.keys()
                        .filter(|k| scalar(k, &m[*k], units).is_some())
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let rows = a
                .iter()
                .map(|r| {
                    cols.iter()
                        .map(|c| {
                            r.get(c)
                                .and_then(|x| scalar(c, x, units))
                                .unwrap_or_default()
                        })
                        .collect()
                })
                .collect();
            sec.tables.push(Table {
                title: label_of(prefix),
                cols: cols.iter().map(|c| col_name(c, units)).collect(),
                rows,
            });
        }
        Value::Array(a) if is_num_array(v) => {
            let key = prefix;
            if a.len() <= 8 {
                let s: Vec<String> = a
                    .iter()
                    .map(|x| fmt_num(key, x.as_f64().unwrap_or(f64::NAN), units))
                    .collect();
                sec.rows.push((label_of(key), s.join(", ")));
            } else {
                sec.tables.push(Table {
                    title: label_of(key),
                    cols: vec!["#".into(), col_name(key, units)],
                    rows: a
                        .iter()
                        .enumerate()
                        .map(|(i, x)| {
                            vec![
                                (i + 1).to_string(),
                                fmt_num(key, x.as_f64().unwrap_or(f64::NAN), units),
                            ]
                        })
                        .collect(),
                });
            }
        }
        Value::Array(a) if a.iter().all(Value::is_string) && !a.is_empty() => {
            let s: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
            sec.rows.push((label_of(prefix), s.join(", ")));
        }
        Value::Null | Value::Array(_) => {}
        x => {
            if let Some(s) = scalar(prefix, x, units) {
                sec.rows.push((label_of(prefix), s));
            }
        }
    }
}

/// Column title: the label with the unit of the user's unit system.
fn col_name(key: &str, units: UnitSystem) -> String {
    let unit = |u: &str| format!("{} [{u}]", label_of(key));
    match unit_of(key) {
        Some(Unit::Dim(d)) => unit(units.show(d, 1.0).1),
        Some(Unit::Deg) => unit("deg"),
        Some(Unit::MPa) => unit("MPa"),
        Some(Unit::KW) => unit("kW"),
        Some(Unit::Sec) => unit("s"),
        None => label_of(key),
    }
}

/// Build the generic view of a tool result. Top-level scalars form a "Summary" section, each
/// top-level object its own section; `suggest`, `tool`, `package` and `warnings` are special.
pub fn view_of(result: &Value, units: UnitSystem) -> View {
    let mut view = View::default();
    let Some(m) = result.as_object() else {
        return view;
    };
    let mut summary = Section {
        title: "Summary".into(),
        ..Section::default()
    };
    for (k, v) in m {
        match k.as_str() {
            "tool" | "options" => {}
            "package" => {
                if let Some(p) = v.as_object() {
                    for (n, ver) in p {
                        view.header
                            .push(format!("{n} {}", ver.as_str().unwrap_or("")));
                    }
                }
            }
            "warnings" | "notes" => {
                if let Some(a) = v.as_array() {
                    view.warnings
                        .extend(a.iter().filter_map(Value::as_str).map(String::from));
                }
            }
            "suggest" => {
                if let Some(s) = v.as_object() {
                    view.suggest = s
                        .iter()
                        .map(|(k, x)| (k.clone(), x.as_f64().filter(|f| f.is_finite())))
                        .collect();
                }
            }
            "converged" if v == &Value::Bool(false) => {
                view.warnings
                    .push("The solver did not converge: treat the numbers with care.".into());
                fill(&mut summary, k, v, units);
            }
            _ if v.is_object() => {
                let mut s = Section {
                    title: label_of(k),
                    ..Section::default()
                };
                fill(&mut s, "", v, units);
                if !s.rows.is_empty() || !s.tables.is_empty() {
                    view.sections.push(s);
                }
            }
            _ => fill(&mut summary, k, v, units),
        }
    }
    if !summary.rows.is_empty() || !summary.tables.is_empty() {
        view.sections.insert(0, summary);
    }
    view
}

// ---------------------------------------------------------------------------------------
// Pure logic: copying suggested values into the project

/// Result of [`apply_suggestions`].
pub struct Applied {
    pub project: Project,
    pub applied: Vec<(String, f64)>,
    pub skipped: Vec<String>,
}

/// Set `suggest` values (dotted paths such as `aero.k1`) on a copy of the project. A key is
/// applied only when it already exists in the project's serialized model as a number and the
/// changed project still validates; everything else is reported as skipped.
pub fn apply_suggestions(
    project: &Project,
    suggest: &[(String, Option<f64>)],
) -> Result<Applied, String> {
    let mut json = serde_json::to_value(project).map_err(|e| e.to_string())?;
    let (mut applied, mut skipped) = (Vec::new(), Vec::new());
    for (key, val) in suggest {
        let Some(x) = val else {
            skipped.push(format!("{key} (no value)"));
            continue;
        };
        let ptr = format!("/{}", key.replace('.', "/"));
        let cur = json.pointer_mut(&ptr);
        if let Some(c) = cur.filter(|c| c.is_number()) {
            *c = serde_json::json!(*x);
            applied.push((key.clone(), *x));
        } else {
            skipped.push(format!("{key} (not in the project model)"));
        }
    }
    let p: Project = serde_json::from_value(json).map_err(|e| e.to_string())?;
    p.validate().map_err(|e| e.to_string())?;
    Ok(Applied {
        project: p,
        applied,
        skipped,
    })
}

// ---------------------------------------------------------------------------------------
// State and UI

type RunReply = (String, Result<Value, String>);

struct Run {
    started: Instant,
}

pub struct State {
    tools: Vec<ToolInfo>,
    listing: bool,
    list_error: Option<String>,
    listed: bool,
    list_tx: mpsc::Sender<Result<Vec<ToolInfo>, String>>,
    list_rx: mpsc::Receiver<Result<Vec<ToolInfo>, String>>,
    run_tx: mpsc::Sender<RunReply>,
    run_rx: mpsc::Receiver<RunReply>,
    running: Vec<(String, Run)>,
    results: Vec<(String, Result<Value, String>, Instant)>,
    python: String,
    message: String,
    /// A project with suggested values applied, waiting for the app to take it.
    applied: Option<(Project, String)>,
}

impl Default for State {
    fn default() -> Self {
        let (list_tx, list_rx) = mpsc::channel();
        let (run_tx, run_rx) = mpsc::channel();
        State {
            tools: Vec::new(),
            listing: false,
            list_error: None,
            listed: false,
            list_tx,
            list_rx,
            run_tx,
            run_rx,
            running: Vec::new(),
            results: Vec::new(),
            python: String::new(),
            message: String::new(),
            applied: None,
        }
    }
}

impl State {
    /// A project with the suggested values the user asked to copy; the app stores it.
    pub fn take_applied(&mut self) -> Option<(Project, String)> {
        self.applied.take()
    }

    fn cfg(&self) -> EngineConfig {
        let t = self.python.trim();
        EngineConfig {
            python: (!t.is_empty()).then(|| PathBuf::from(t)),
            engine: None,
        }
    }

    fn start_list(&mut self, ctx: &egui::Context) {
        if self.listing {
            return;
        }
        self.listing = true;
        self.listed = true;
        let (cfg, tx, ctx) = (self.cfg(), self.list_tx.clone(), ctx.clone());
        crate::plat::spawn("analysis-list", move || {
            let _ = tx.send(acd_mdo::list_tools(&cfg).map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
    }

    fn start_run(&mut self, name: &str, project: &Project, ctx: &egui::Context) {
        if self.running.iter().any(|(n, _)| n == name) {
            return;
        }
        self.running.push((
            name.to_string(),
            Run {
                started: Instant::now(),
            },
        ));
        self.message.clear();
        let (cfg, tx, ctx, name, project) = (
            self.cfg(),
            self.run_tx.clone(),
            ctx.clone(),
            name.to_string(),
            project.clone(),
        );
        crate::plat::spawn(&format!("analysis-{name}"), move || {
            let r = acd_mdo::run_tool(&name, &project, &cfg).map_err(|e| e.to_string());
            let _ = tx.send((name, r));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(r) = self.list_rx.try_recv() {
            self.listing = false;
            match r {
                Ok(t) => {
                    self.tools = t;
                    self.list_error = None;
                }
                Err(e) => self.list_error = Some(e),
            }
        }
        while let Ok((name, r)) = self.run_rx.try_recv() {
            self.running.retain(|(n, _)| *n != name);
            self.results.retain(|(n, _, _)| *n != name);
            self.results.push((name, r, Instant::now()));
        }
        if self.listing || !self.running.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

pub fn show(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    state.poll(ctx.egui);
    if !state.listed {
        state.start_list(ctx.egui);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.heading("OpenMDAO analysis tools");
        help::tip(ui, "tools.openmdao");
        if state.listing {
            ui.spinner();
        } else if ui.button("Re-detect").clicked() {
            state.start_list(ctx.egui);
        }
    });
    ui.label(
        RichText::new(
            "Python packages run on the sized design through the OpenMDAO engine. Settings live in the project's [tools.NAME] tables and [tools.inputs]. Nothing runs until you press Run.",
        )
        .small(),
    );
    ui.horizontal(|ui| {
        ui.label("Python");
        let r = ui.add(
            egui::TextEdit::singleline(&mut state.python)
                .hint_text("blank: ACD_PYTHON, bundled runtime, then PATH")
                .desired_width(380.0),
        );
        if r.lost_focus() && r.changed() {
            state.start_list(ctx.egui);
        }
    });
    if let Some(e) = &state.list_error {
        // A Python traceback is not a message: show its last line and the fix, and keep the rest behind a fold.
        let last = e
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("unknown error");
        ui.colored_label(
            AMBER,
            format!(
                "The analysis engine is not available ({last}). The Windows installer bundles it; elsewhere install OpenMDAO (pip install -r python/requirements.txt) or set the Python path above."
            ),
        );
        if e.lines().count() > 1 {
            egui::CollapsingHeader::new("Details").show(ui, |ui| {
                ui.label(RichText::new(e.as_str()).small().monospace());
            });
        }
    }
    let tools = state.tools.clone();
    for t in &tools {
        tool_card(state, t, ui, ctx);
    }
    if !state.message.is_empty() {
        ui.label(RichText::new(&state.message).small());
    }
}

fn tool_card(state: &mut State, t: &ToolInfo, ui: &mut egui::Ui, ctx: &Ctx) {
    let running = state
        .running
        .iter()
        .find(|(n, _)| *n == t.name)
        .map(|(_, r)| r.started);
    ui.add_space(4.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&t.name).strong().size(15.0));
            help::tip(ui, &format!("tools.{}", t.name));
            ui.label(&t.description);
            if t.available {
                ui.colored_label(GREEN, "installed");
            } else {
                ui.colored_label(
                    GRAY,
                    format!("not installed: pip install {}", t.missing.join(" ")),
                );
            }
        });
        ui.horizontal(|ui| {
            let hover = if t.available {
                "A run is in progress"
            } else {
                "The Python package is not installed"
            };
            if ui
                .add_enabled(t.available && running.is_none(), egui::Button::new("Run"))
                .on_disabled_hover_text(hover)
                .clicked()
            {
                state.start_run(&t.name, ctx.project, ctx.egui);
            }
            if let Some(s) = running {
                ui.spinner();
                ui.label(format!("running {:.0} s", s.elapsed().as_secs_f64()));
            }
        });
        let Some((_, res, at)) = state.results.iter().find(|(n, _, _)| *n == t.name) else {
            return;
        };
        match res {
            Err(e) => {
                ui.colored_label(RED, RichText::new("Failed").strong());
                ui.label(RichText::new(e).monospace().small());
            }
            Ok(v) => {
                let view = view_of(v, ctx.units);
                ui.label(
                    RichText::new(format!(
                        "{} finished {:.0} s ago",
                        view.header.join(", "),
                        at.elapsed().as_secs_f64()
                    ))
                    .small(),
                );
                result_panel(ui, &t.name, &view);
                let suggest = view.suggest.clone();
                if !suggest.is_empty() {
                    ui.horizontal(|ui| {
                        if ui
                            .button("Copy suggested values into the project")
                            .on_hover_text(
                                suggest
                                    .iter()
                                    .map(|(k, v)| {
                                        format!("{k} = {}", v.map_or("n/a".into(), plain))
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            )
                            .clicked()
                        {
                            match apply_suggestions(ctx.project, &suggest) {
                                Ok(a) if !a.applied.is_empty() => {
                                    let mut msg = format!(
                                        "Applied {}",
                                        a.applied
                                            .iter()
                                            .map(|(k, x)| format!("{k} = {}", plain(*x)))
                                            .collect::<Vec<_>>()
                                            .join(", ")
                                    );
                                    if !a.skipped.is_empty() {
                                        msg += &format!("; skipped {}", a.skipped.join(", "));
                                    }
                                    state.message = msg.clone();
                                    state.applied = Some((a.project, msg));
                                }
                                Ok(a) => {
                                    state.message =
                                        format!("Nothing applied: {}", a.skipped.join(", "))
                                }
                                Err(e) => {
                                    state.message =
                                        format!("Could not apply the suggested values: {e}")
                                }
                            }
                        }
                        help::tip(ui, "tools.suggest");
                    });
                }
            }
        }
    });
}

fn result_panel(ui: &mut egui::Ui, tool: &str, view: &View) {
    for w in &view.warnings {
        ui.colored_label(AMBER, format!("warning: {w}"));
    }
    for (i, s) in view.sections.iter().enumerate() {
        egui::CollapsingHeader::new(RichText::new(&s.title).strong())
            .id_salt((tool, "sec", i))
            .default_open(true)
            .show(ui, |ui| {
                if !s.rows.is_empty() {
                    egui::Grid::new((tool, "rows", i))
                        .striped(true)
                        .spacing([20.0, 3.0])
                        .show(ui, |ui| {
                            for (k, v) in &s.rows {
                                ui.label(k);
                                ui.label(v);
                                ui.end_row();
                            }
                        });
                }
                for (j, t) in s.tables.iter().enumerate() {
                    ui.label(RichText::new(&t.title).small().strong());
                    egui::ScrollArea::both()
                        .id_salt((tool, "tscroll", i, j))
                        .max_height(220.0)
                        .show(ui, |ui| {
                            egui::Grid::new((tool, "table", i, j))
                                .striped(true)
                                .spacing([14.0, 2.0])
                                .show(ui, |ui| {
                                    for c in &t.cols {
                                        ui.label(RichText::new(c).small().strong());
                                    }
                                    ui.end_row();
                                    for r in &t.rows {
                                        for c in r {
                                            ui.label(RichText::new(c).monospace().small());
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn units_follow_key_suffix_and_switch() {
        assert_eq!(fmt_num("tip_deflection_m", 1.0, UnitSystem::Si), "1.000 m");
        assert!(fmt_num("tip_deflection_m", 1.0, UnitSystem::Imperial).ends_with("ft"));
        assert!(fmt_num("wing_mass_kg", 100.0, UnitSystem::Imperial).ends_with("lb"));
        assert_eq!(fmt_num("stress_pa", 450e6, UnitSystem::Si), "450.0 MPa");
        assert_eq!(fmt_num("CL", 0.5, UnitSystem::Si), "0.5000");
        assert_eq!(label_of("max_deflection_m"), "max deflection");
    }

    #[test]
    fn view_has_sections_tables_warnings_and_suggest() {
        let r = json!({
            "tool": "x", "package": {"openaerostruct": "2.9"}, "converged": false,
            "cruise": {"CL": 0.5, "max_deflection_m": 0.3},
            "lapse": {"mach": [0.0, 0.2, 0.4], "thrust_n": [100.0, 90.0, 80.0]},
            "warnings": ["careful"],
            "suggest": {"aero.k1": 0.05, "nope": null}
        });
        let v = view_of(&r, UnitSystem::Si);
        assert_eq!(v.header, vec!["openaerostruct 2.9"]);
        assert_eq!(v.warnings.len(), 2);
        assert!(v
            .sections
            .iter()
            .any(|s| s.title == "cruise" && s.rows.len() == 2));
        let lapse = v.sections.iter().find(|s| s.title == "lapse").unwrap();
        assert_eq!(lapse.tables[0].rows.len(), 3);
        assert_eq!(lapse.tables[0].cols.len(), 2);
        assert_eq!(v.suggest.len(), 2);
    }

    #[test]
    fn suggestions_apply_only_to_existing_keys() {
        let p = Project::from_toml(include_str!("../../../examples/class_trainer.toml")).unwrap();
        let s = vec![
            ("aero.k1".to_string(), Some(0.061)),
            ("masses.wing_mass_per_area".to_string(), Some(31.0)),
            ("aero.not_a_field".to_string(), Some(1.0)),
            ("aero.cd0".to_string(), None),
        ];
        let a = apply_suggestions(&p, &s).unwrap();
        assert_eq!(a.project.aero.k1, 0.061);
        assert!(a.applied.iter().any(|(k, _)| k == "aero.k1"));
        assert!(a.skipped.iter().any(|k| k.starts_with("aero.not_a_field")));
        assert!(a.skipped.iter().any(|k| k.starts_with("aero.cd0")));
        let bad = apply_suggestions(&p, &[("aero.k1".into(), Some(-1.0))]);
        assert!(bad.is_err(), "invalid values must not reach the project");
    }
}
