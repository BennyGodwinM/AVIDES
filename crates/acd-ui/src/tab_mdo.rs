//! OpenMDAO tab: engine status, [mdo] option controls, background optimizer run and results.
//!
//! Everything slow (the Python doctor and the optimizer itself) runs on its own thread and
//! reports back over an mpsc channel that is polled with `try_recv` each frame. Runs are
//! latest-wins: each carries a generation number and a result whose generation is no longer
//! current is dropped. The optimizer runs through `acd_mdo::run_live`: stage, job count, objective
//! trace and the design point found so far stream into the tab, and "Cancel" stops the engine.

use crate::Ctx;
use acd_core::units::{Dim, UnitSystem};
use acd_core::{Project, Solution};
use acd_mdo::EngineConfig;
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Line, PlotPoints, Points};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc;
use web_time::Instant;

const OPTIMIZERS: [&str; 3] = ["SLSQP", "COBYLA", "trust-constr"];
const OBJECTIVES: [(&str, &str); 6] = [
    ("takeoff_weight", "takeoff weight"),
    ("empty_weight", "empty weight"),
    ("fuel_weight", "fuel weight"),
    ("wing_area", "wing area"),
    ("installed", "installed thrust / power"),
    ("cost", "program cost per aircraft"),
];
/// (path, label, lower, upper) presets for a one-parameter study (values in SI).
const PARAM_PRESETS: [(&str, &str, f64, f64); 4] = [
    ("aero.cd0", "zero-lift drag CD0", 0.018, 0.026),
    ("aero.k1", "induced drag K1", 0.05, 0.09),
    ("aero.cl_max_takeoff", "CLmax takeoff", 1.6, 2.4),
    ("aero.cl_max_landing", "CLmax landing", 1.8, 2.8),
];
const GREEN: Color32 = Color32::from_rgb(70, 170, 90);
const RED: Color32 = Color32::from_rgb(225, 87, 89);
const AMBER: Color32 = Color32::from_rgb(230, 170, 60);
const BLUE: Color32 = Color32::from_rgb(78, 121, 167);

enum Msg {
    Doctor(Result<Value, String>),
    Run {
        generation: u64,
        result: Result<Value, String>,
        seconds: f64,
    },
    Progress {
        generation: u64,
        event: acd_mdo::Progress,
    },
}

/// What the engine has reported so far for the running job.
#[derive(Default, Clone)]
struct Live {
    stage: String,
    stage_index: usize,
    stage_total: usize,
    iterations: u64,
    objective: Option<f64>,
    design: Option<(f64, f64, f64, String)>,
    jobs: Option<(usize, usize)>,
    best: Vec<f64>,
}

pub struct State {
    // engine location overrides
    python: String,
    engine: String,
    doctor: Option<Result<Value, String>>,
    doctor_busy: bool,
    // options
    optimizer: usize,
    /// 0 = OpenMDAO (Python), 1 = native Rust optimizer (falls back to Python when it cannot run the problem).
    engine_mode: usize,
    objective: usize,
    /// Blend several objectives into one weighted sum (each divided by its starting value).
    blend: bool,
    blend_weights: [f64; OBJECTIVES.len()],
    multistart: u32,
    tol_exp: f64,
    maxiter: u32,
    seed: u32,
    workers: u32,
    check_totals: bool,
    sensitivities: bool,
    pareto: bool,
    pareto_a: usize,
    pareto_b: usize,
    pareto_points: u32,
    doe: bool,
    doe_method: usize,
    doe_samples: u32,
    /// Extra project parameters sampled by the DOE: (preset index, lower, upper).
    doe_params: Vec<(usize, f64, f64)>,
    study: bool,
    study_preset: usize,
    study_lower: f64,
    study_upper: f64,
    study_points: u32,
    // run
    generation: u64,
    running: bool,
    started: Option<Instant>,
    result: Option<Result<Value, String>>,
    result_project: String,
    /// Hash of the project the last run started from, to tell when edits made it stale.
    result_fp: u64,
    result_seconds: f64,
    out_dir: String,
    note: String,
    autorun_pending: bool,
    /// Set by the top-bar Optimize button; the next frame of this tab starts a run.
    run_requested: bool,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    live: Live,
    cancel_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl State {
    /// Ask the optimizer tab to start a run on its next frame (top-bar button).
    pub fn request_run(&mut self) {
        self.run_requested = true;
    }

    /// Drain engine messages even when the tab is not visible, so the top bar stays truthful.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// `None` when there is no finished run; otherwise whether the project is still the one that was optimized.
    pub fn freshness(&self, p: &Project) -> Option<bool> {
        match &self.result {
            Some(Ok(_)) if !self.running => Some(crate::sig::project_hash(p) == self.result_fp),
            _ => None,
        }
    }
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        State {
            python: String::new(),
            engine: String::new(),
            doctor: None,
            doctor_busy: false,
            optimizer: 0,
            engine_mode: usize::from(crate::plat::native_only()),
            objective: 0,
            blend: false,
            blend_weights: [0.0; OBJECTIVES.len()],
            multistart: 0,
            tol_exp: -10.0,
            maxiter: 300,
            seed: 0,
            workers: 0,
            check_totals: true,
            sensitivities: true,
            pareto: false,
            pareto_a: 0,
            pareto_b: 4,
            pareto_points: 7,
            doe: std::env::var_os("ACD_UI_DOE").is_some(),
            doe_method: 0,
            doe_samples: 60,
            doe_params: Vec::new(),
            study: false,
            study_preset: 0,
            study_lower: PARAM_PRESETS[0].2,
            study_upper: PARAM_PRESETS[0].3,
            study_points: 5,
            generation: 0,
            running: false,
            started: None,
            result: None,
            result_project: String::new(),
            result_fp: 0,
            result_seconds: 0.0,
            out_dir: String::new(),
            note: String::new(),
            autorun_pending: std::env::var_os("ACD_UI_AUTORUN").is_some(),
            run_requested: false,
            tx,
            rx,
            live: Live::default(),
            cancel_flag: Default::default(),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Pure logic

impl State {
    fn engine_config(&self) -> EngineConfig {
        let p = |s: &str| (!s.trim().is_empty()).then(|| PathBuf::from(s.trim()));
        EngineConfig {
            python: p(&self.python),
            engine: p(&self.engine),
        }
    }

    /// A single objective name, or a `{name: weight}` table when blending is on and at least one
    /// weight is positive.
    fn objective_json(&self) -> Value {
        if self.blend {
            let m: serde_json::Map<String, Value> = OBJECTIVES
                .iter()
                .zip(self.blend_weights)
                .filter(|(_, w)| *w > 0.0)
                .map(|((k, _), w)| ((*k).to_string(), json!(w)))
                .collect();
            if !m.is_empty() {
                return Value::Object(m);
            }
        }
        json!(OBJECTIVES[self.objective].0)
    }

    /// The `[mdo]` options object sent to the engine (only keys the engine knows).
    fn options_json(&self) -> Value {
        let mut o = json!({
            "engine": if self.engine_mode == 1 { "native" } else { "python" },
            // The browser build has only the built-in SLSQP; COBYLA and trust-constr are SciPy.
            "optimizer": OPTIMIZERS[if crate::plat::native_only() { 0 } else { self.optimizer }],
            "objective": self.objective_json(),
            "tol": 10f64.powf(self.tol_exp),
            "maxiter": self.maxiter,
            "multistart": self.multistart,
            "seed": self.seed,
            "workers": self.workers,
            "check_totals": self.check_totals,
            "sensitivities": self.sensitivities,
        });
        if crate::plat::native_only() {
            o["engine"] = json!("native");
        }
        if self.pareto && self.pareto_a != self.pareto_b {
            o["pareto"] = json!({
                "objectives": [OBJECTIVES[self.pareto_a].0, OBJECTIVES[self.pareto_b].0],
                "points": self.pareto_points,
            });
        }
        if self.doe {
            let params: Vec<Value> = self
                .doe_params
                .iter()
                .filter(|(_, lo, hi)| lo < hi)
                .map(|(i, lo, hi)| json!({"param": PARAM_PRESETS[*i].0, "lower": lo, "upper": hi}))
                .collect();
            o["doe"] = json!({"method": DOE_METHODS[self.doe_method].0, "samples": self.doe_samples, "parameters": params});
        }
        if self.study {
            o["parametric"] = json!([{
                "param": PARAM_PRESETS[self.study_preset].0,
                "lower": self.study_lower,
                "upper": self.study_upper,
                "points": self.study_points,
            }]);
        }
        o
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Doctor(r) => {
                    self.doctor = Some(r);
                    self.doctor_busy = false;
                }
                Msg::Run {
                    generation,
                    result,
                    seconds,
                } => {
                    if generation == self.generation {
                        self.running = false;
                        self.result_seconds = seconds;
                        self.result = Some(result);
                    }
                }
                Msg::Progress { generation, event } => {
                    if generation == self.generation {
                        self.apply_progress(event);
                    }
                }
            }
        }
        if self.running || self.doctor_busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn apply_progress(&mut self, e: acd_mdo::Progress) {
        use acd_mdo::Progress::*;
        let l = &mut self.live;
        match e {
            Stage {
                name, index, total, ..
            } => {
                l.stage = name;
                l.stage_index = index;
                l.stage_total = total;
                l.jobs = None;
            }
            Iteration { n, objective, .. } => {
                l.iterations = n;
                l.objective = Some(objective);
                if l.best.len() < 400 {
                    l.best.push(objective);
                } else {
                    // keep the trace bounded: thin it by half
                    let thinned: Vec<f64> = l.best.iter().step_by(2).copied().collect();
                    l.best = thinned;
                    l.best.push(objective);
                }
            }
            Jobs { done, total, .. } => l.jobs = Some((done, total)),
            Design {
                ws,
                loading,
                w0,
                status,
                ..
            } => l.design = Some((ws, loading, w0, status)),
            _ => {}
        }
    }

    fn start_doctor(&mut self, ctx: &egui::Context) {
        if crate::plat::native_only() {
            // Browser build: no Python; the built-in Rust optimizer is always available.
            self.doctor = Some(Ok(json!({ "web": true })));
            return;
        }
        self.doctor_busy = true;
        let (tx, cfg, ctx) = (self.tx.clone(), self.engine_config(), ctx.clone());
        crate::plat::spawn("mdo-doctor", move || {
            let r = acd_mdo::doctor(&cfg).map_err(|e| e.to_string());
            let _ = tx.send(Msg::Doctor(r));
            ctx.request_repaint();
        });
    }

    fn start_run(
        &mut self,
        project: &Project,
        solution: Option<&Solution>,
        units: UnitSystem,
        ctx: &egui::Context,
    ) {
        self.generation += 1;
        let generation = self.generation;
        self.running = true;
        self.started = Some(Instant::now());
        self.note.clear();
        self.live = Live::default();
        self.cancel_flag
            .store(true, std::sync::atomic::Ordering::SeqCst); // stop any earlier run
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.cancel_flag = cancel.clone();
        self.result_project = project.name.clone();
        self.result_fp = crate::sig::project_hash(project);
        let (tx, cfg, ctx) = (self.tx.clone(), self.engine_config(), ctx.clone());
        let (project, solution, options) =
            (project.clone(), solution.cloned(), self.options_json());
        let out = (!self.out_dir.trim().is_empty()).then(|| PathBuf::from(self.out_dir.trim()));
        let unit_name = if units == UnitSystem::Si {
            "si"
        } else {
            "imperial"
        };
        crate::plat::spawn(&format!("mdo-run-{generation}"), move || {
            let t0 = Instant::now();
            let (ptx, pctx) = (tx.clone(), ctx.clone());
            let mut on_event = move |event: acd_mdo::Progress| {
                let _ = ptx.send(Msg::Progress { generation, event });
                pctx.request_repaint();
            };
            let result = acd_mdo::run_live(
                &project,
                options,
                solution.as_ref(),
                out.as_deref(),
                Some(unit_name),
                &cfg,
                &cancel,
                &mut on_event,
            )
            .map_err(|e| e.to_string());
            let _ = tx.send(Msg::Run {
                generation,
                result,
                seconds: t0.elapsed().as_secs_f64(),
            });
            ctx.request_repaint();
        });
    }

    fn cancel(&mut self) {
        self.generation += 1;
        self.running = false;
        self.cancel_flag
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.note = "Run cancelled; the engine is stopping.".into();
    }
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

/// Display dimension of an engine objective name. `installed` is a force for T/W projects
/// and a power for P/W projects (decided by the axis label).
fn objective_dim(name: &str) -> Option<Dim> {
    match name {
        "takeoff_weight" | "empty_weight" | "fuel_weight" => Some(Dim::Mass),
        "wing_area" => Some(Dim::Area),
        "cost" => None,
        _ => None,
    }
}

fn fmt_objective(name: &str, si: f64, units: UnitSystem, axis_label: &str) -> String {
    if name == "cost" {
        // USD per aircraft (Raymer DAPCA IV, escalated); money has no unit system.
        return format!("${:.2} M", si / 1.0e6);
    }
    if let Some(d) = objective_dim(name) {
        return units.fmt(d, si);
    }
    if axis_label.starts_with('T') {
        return units.fmt(Dim::Force, si);
    }
    match units {
        UnitSystem::Si => format!("{:.1} kW", si / 1000.0),
        UnitSystem::Imperial => format!("{:.0} hp", si / 745.699_872),
    }
}

fn objective_label(name: &str) -> &str {
    OBJECTIVES
        .iter()
        .find(|(k, _)| *k == name)
        .map_or(name, |(_, l)| l)
}

/// Compact scientific formatting that keeps tiny residuals readable.
fn sci(x: f64) -> String {
    if x == 0.0 {
        "0".into()
    } else if x.abs() < 1e-3 || x.abs() >= 1e5 {
        format!("{x:.2e}")
    } else {
        format!("{x:.4}")
    }
}

/// Top `n` sensitivities by absolute elasticity: (label, elasticity, derivative).
fn top_sensitivities(result: &Value, n: usize) -> Vec<(String, f64, f64)> {
    let mut v: Vec<(String, f64, f64)> = result
        .get("sensitivities")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    let e = num(s, "elasticity")?;
                    let label = s
                        .get("label")
                        .and_then(Value::as_str)
                        .or_else(|| s.get("param").and_then(Value::as_str))?;
                    e.is_finite().then(|| {
                        (
                            label.to_string(),
                            e,
                            num(s, "derivative").unwrap_or(f64::NAN),
                        )
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    v.truncate(n);
    v
}

fn active_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------------------
// UI

pub fn show(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    state.poll(ctx.egui);
    if state.run_requested && state.doctor.is_some() && !state.running {
        state.run_requested = false;
        state.start_run(ctx.project, ctx.solution, ctx.units, ctx.egui);
    }
    if state.doctor.is_none() && !state.doctor_busy {
        state.start_doctor(ctx.egui);
    }
    if state.autorun_pending && state.doctor.is_some() && !state.running {
        state.autorun_pending = false;
        state.multistart = 3;
        state.pareto = true;
        state.study = true;
        state.start_run(ctx.project, ctx.solution, ctx.units, ctx.egui);
    }
    // Without the Advanced switch: the run button, the result and what limits it.
    let advanced = crate::advanced::on();
    if advanced {
        egui::SidePanel::left("mdo_options")
            .resizable(true)
            .default_width(310.0)
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| options_panel(state, ui, ctx));
            });
    }
    egui::CentralPanel::default().show_inside(ui, |ui| {
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if let Some(y) = std::env::var("ACD_UI_SCROLL")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
        {
            area = area.vertical_scroll_offset(y); // screenshot aid
        }
        area.show(ui, |ui| {
            if !advanced {
                run_row(state, ui, ctx);
                ui.add_space(8.0);
            }
            results_panel(state, ui, ctx);
        });
    });
}

fn engine_status(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Engine").strong());
        match &state.doctor {
            _ if state.doctor_busy => {
                ui.spinner();
                ui.label("checking Python and OpenMDAO...");
            }
            Some(Ok(v)) if crate::plat::native_only() && v.get("web").is_some() => {
                ui.colored_label(GREEN, "ready: built-in Rust optimizer (no Python needed)");
            }
            Some(Ok(v)) => {
                let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("?").to_string();
                ui.colored_label(
                    GREEN,
                    format!(
                        "ready: Python {}, OpenMDAO {}, SciPy {}",
                        s("python"),
                        s("openmdao"),
                        s("scipy")
                    ),
                );
            }
            Some(Err(e)) => {
                // A Python traceback is not a message: show its last line and keep the rest behind a fold.
                let last = e
                    .lines()
                    .rev()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("unknown error");
                ui.horizontal(|ui| {
                    ui.colored_label(RED, "not available");
                    crate::help::link(ui, "errors.engine", "What does this mean?");
                });
                ui.label(last);
                if e.lines().count() > 1 {
                    egui::CollapsingHeader::new("Details").show(ui, |ui| {
                        ui.label(RichText::new(e.as_str()).small().monospace());
                    });
                }
            }
            None => {}
        }
        if !crate::plat::native_only()
            && ui.small_button("Re-check").clicked()
            && !state.doctor_busy
        {
            state.start_doctor(ctx.egui);
        }
    });
    if let Some(Err(_)) = &state.doctor {
        ui.label(RichText::new("Install: python -m pip install openmdao numpy scipy   (or set the paths below). The Rust solver keeps working without it.").small());
    }
}

fn options_panel(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    ui.heading("OpenMDAO optimizer");
    engine_status(state, ui, ctx);
    ui.separator();
    if !crate::plat::native_only() {
        egui::CollapsingHeader::new("Engine location")
            .default_open(false)
            .show(ui, |ui| {
                ui.label("Python interpreter (blank: ACD_PYTHON, bundled, PATH)");
                ui.add(egui::TextEdit::singleline(&mut state.python).desired_width(f32::INFINITY));
                ui.label("Folder containing acd_mdo/ (blank: automatic)");
                ui.add(egui::TextEdit::singleline(&mut state.engine).desired_width(f32::INFINITY));
            });
    }
    ui.add_space(4.0);
    egui::Grid::new("mdo_opts").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
        ui.label("Engine");
        egui::ComboBox::from_id_salt("mdo_engine")
            .selected_text(if state.engine_mode == 1 { "Native Rust (no Python)" } else { "OpenMDAO (Python)" })
            .show_ui(ui, |ui| {
                if !crate::plat::native_only() {
                    ui.selectable_value(&mut state.engine_mode, 0, "OpenMDAO (Python)");
                }
                ui.selectable_value(&mut state.engine_mode, 1, "Native Rust (no Python)");
            })
            .response
            .on_hover_text("Native: built-in SLSQP, starts instantly and needs no Python. Handles every objective (weight, area, thrust, cost, blends), multistart, Pareto fronts, parametric studies, design of experiments, wing geometry with any method, drag buildup and CFD polars, and any numeric design variable. COBYLA, trust-constr and pyOptSparse optimizers run on OpenMDAO (desktop only).");
        ui.end_row();
        ui.label("Optimizer");
        let web = crate::plat::native_only();
        if web {
            state.optimizer = 0;
        }
        egui::ComboBox::from_id_salt("mdo_opt")
            .selected_text(OPTIMIZERS[state.optimizer])
            .show_ui(ui, |ui| {
                for (i, o) in OPTIMIZERS.iter().enumerate() {
                    if web && i != 0 {
                        // SciPy optimizers need the desktop app; shown, not selectable.
                        ui.add_enabled(false, egui::Button::selectable(false, format!("{o} (desktop app only)")));
                    } else {
                        ui.selectable_value(&mut state.optimizer, i, *o);
                    }
                }
            })
            .response
            .on_hover_text(if web {
                "SLSQP, the built-in gradient optimizer. COBYLA and trust-constr are SciPy methods that run on OpenMDAO in the desktop app."
            } else {
                "SLSQP runs in either engine. COBYLA and trust-constr run on OpenMDAO (Python), so choosing one switches a native run over to it."
            });
        ui.end_row();
        ui.label("Objective");
        egui::ComboBox::from_id_salt("mdo_obj").selected_text(OBJECTIVES[state.objective].1).show_ui(ui, |ui| {
            for (i, (_, l)) in OBJECTIVES.iter().enumerate() {
                ui.selectable_value(&mut state.objective, i, *l);
            }
        });
        ui.end_row();
        ui.label("Blend objectives");
        ui.checkbox(&mut state.blend, "weighted sum")
            .on_hover_text("Minimise a weighted sum of several objectives, each divided by its value at the starting design so the weights are comparable. Weights of 0 leave an objective out. With a blend, result tables show the first objective of the blend.");
        ui.end_row();
        if state.blend {
            for (i, (_, l)) in OBJECTIVES.iter().enumerate() {
                ui.label(format!("  weight: {l}"));
                ui.add(egui::DragValue::new(&mut state.blend_weights[i]).range(0.0..=100.0).speed(0.05).fixed_decimals(2));
                ui.end_row();
            }
            if state.blend_weights.iter().all(|w| *w <= 0.0) {
                ui.label("");
                ui.colored_label(AMBER, "Set at least one weight above 0; until then the single objective above is used.");
                ui.end_row();
            }
        }
        ui.label("Multistart");
        ui.add(egui::DragValue::new(&mut state.multistart).range(0..=256).suffix(" starts")).on_hover_text("Latin-hypercube starting points; 0 = single start. Runs in a process pool.");
        ui.end_row();
        ui.label("Tolerance");
        ui.add(egui::Slider::new(&mut state.tol_exp, -14.0..=-4.0).custom_formatter(|v, _| format!("1e{v:.0}")).step_by(1.0));
        ui.end_row();
        ui.label("Max iterations");
        ui.add(egui::DragValue::new(&mut state.maxiter).range(10..=5000));
        ui.end_row();
        ui.label("Random seed");
        ui.add(egui::DragValue::new(&mut state.seed).range(0..=u32::MAX));
        ui.end_row();
        ui.label("Worker processes");
        ui.add(egui::DragValue::new(&mut state.workers).range(0..=64).custom_formatter(|v, _| if v == 0.0 { "auto".into() } else { format!("{v:.0}") }))
            .on_hover_text("For multistart, Pareto and parametric studies. Auto uses all cores once a batch has 48+ runs.");
        ui.end_row();
    });
    ui.checkbox(
        &mut state.check_totals,
        "Check derivatives against finite differences",
    );
    ui.checkbox(&mut state.sensitivities, "Post-optimal sensitivities");
    ui.separator();
    ui.checkbox(&mut state.pareto, "Pareto front (epsilon-constraint)");
    if state.pareto {
        ui.horizontal(|ui| {
            for (id, which) in [("pa", true), ("pb", false)] {
                let cur = if which {
                    &mut state.pareto_a
                } else {
                    &mut state.pareto_b
                };
                egui::ComboBox::from_id_salt(id)
                    .width(120.0)
                    .selected_text(OBJECTIVES[*cur].1)
                    .show_ui(ui, |ui| {
                        for (i, (_, l)) in OBJECTIVES.iter().enumerate() {
                            ui.selectable_value(cur, i, *l);
                        }
                    });
                if which {
                    ui.label("vs");
                }
            }
        });
        ui.add(egui::Slider::new(&mut state.pareto_points, 3..=25).text("points"));
        if state.pareto_a == state.pareto_b {
            ui.colored_label(AMBER, "Pick two different objectives.");
        }
    }
    ui.checkbox(
        &mut state.doe,
        "Design of experiments (sample the design space)",
    );
    if state.doe {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("doe_method")
                .selected_text(DOE_METHODS[state.doe_method].1)
                .show_ui(ui, |ui| {
                    for (i, m) in DOE_METHODS.iter().enumerate() {
                        ui.selectable_value(&mut state.doe_method, i, m.1);
                    }
                });
            ui.add(egui::DragValue::new(&mut state.doe_samples).range(4..=2000).suffix(" samples"));
        })
        .response
        .on_hover_text("Evaluates the model (no optimization) at sampled wing loadings, thrust/power loadings and design variables, then ranks which variables move the objective. Needs the OpenMDAO engine.");
        let mut remove = None;
        for (k, (i, lo, hi)) in state.doe_params.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let before = *i;
                egui::ComboBox::from_id_salt(("doe_param", k))
                    .width(120.0)
                    .selected_text(PARAM_PRESETS[*i].1)
                    .show_ui(ui, |ui| {
                        for (j, p) in PARAM_PRESETS.iter().enumerate() {
                            ui.selectable_value(i, j, p.1);
                        }
                    });
                if before != *i {
                    *lo = PARAM_PRESETS[*i].2;
                    *hi = PARAM_PRESETS[*i].3;
                }
                ui.add(egui::DragValue::new(lo).speed(0.001));
                ui.label("to");
                ui.add(egui::DragValue::new(hi).speed(0.001));
                if ui.small_button("×").clicked() {
                    remove = Some(k);
                }
            });
        }
        if let Some(k) = remove {
            state.doe_params.remove(k);
        }
        if state.doe_params.len() < PARAM_PRESETS.len()
            && ui
                .button("Also sample a parameter")
                .on_hover_text("Adds a project parameter (such as CD0) to the sampled space so its effect is ranked with the others. The optimum itself does not change.")
                .clicked()
        {
            let used: Vec<usize> = state.doe_params.iter().map(|p| p.0).collect();
            if let Some(i) = (0..PARAM_PRESETS.len()).find(|i| !used.contains(i)) {
                state.doe_params.push((i, PARAM_PRESETS[i].2, PARAM_PRESETS[i].3));
            }
        }
    }
    ui.checkbox(&mut state.study, "Parametric study");
    if state.study {
        let before = state.study_preset;
        egui::ComboBox::from_id_salt("preset")
            .selected_text(PARAM_PRESETS[state.study_preset].1)
            .show_ui(ui, |ui| {
                for (i, p) in PARAM_PRESETS.iter().enumerate() {
                    ui.selectable_value(&mut state.study_preset, i, p.1);
                }
            });
        if before != state.study_preset {
            state.study_lower = PARAM_PRESETS[state.study_preset].2;
            state.study_upper = PARAM_PRESETS[state.study_preset].3;
        }
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut state.study_lower).speed(0.001));
            ui.label("to");
            ui.add(egui::DragValue::new(&mut state.study_upper).speed(0.001));
            ui.add(
                egui::DragValue::new(&mut state.study_points)
                    .range(2..=40)
                    .suffix(" pts"),
            );
        });
    }
    ui.separator();
    ui.label("Write mdo.json, HTML report and CSVs to (optional)");
    ui.add(
        egui::TextEdit::singleline(&mut state.out_dir)
            .hint_text("folder path")
            .desired_width(f32::INFINITY),
    );
    ui.add_space(6.0);
    run_row(state, ui, ctx);
}

fn run_row(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    ui.horizontal(|ui| {
        let ready = matches!(state.doctor, Some(Ok(_)));
        if ui
            .add_enabled(
                !state.running,
                egui::Button::new(RichText::new("Run optimizer").strong()),
            )
            .on_disabled_hover_text("A run is in progress")
            .clicked()
        {
            state.start_run(ctx.project, ctx.solution, ctx.units, ctx.egui);
        }
        if state.running {
            if ui.button("Cancel").clicked() {
                state.cancel();
            }
            ui.spinner();
            ui.label(format!(
                "{:.0} s",
                state.started.map_or(0.0, |t| t.elapsed().as_secs_f64())
            ));
        } else if !ready && state.doctor.is_some() {
            ui.label(RichText::new("engine unavailable").color(AMBER));
        }
    });
    if !state.note.is_empty() {
        ui.label(RichText::new(&state.note).italics());
    }
}

fn results_panel(state: &State, ui: &mut egui::Ui, ctx: &Ctx) {
    let u = ctx.units;
    match &state.result {
        None => {
            if state.running {
                live_panel(state, ui, u);
            } else {
                ui.label("Press Run optimizer. It finds the best design point under your requirements and shows which ones limit it.");
            }
        }
        Some(Err(e)) => {
            ui.colored_label(RED, RichText::new("The optimizer run failed").strong());
            ui.add(
                egui::TextEdit::multiline(&mut e.as_str())
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace),
            );
        }
        Some(Ok(r)) => {
            if state.running {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Showing the previous result; a new run is in progress...");
                });
            }
            result_view(r, state, ui, u);
        }
    }
}

/// Progress while a run is in flight: stage, job count, the objective trace and the design point found so far.
fn live_panel(state: &State, ui: &mut egui::Ui, u: UnitSystem) {
    let l = &state.live;
    ui.horizontal(|ui| {
        ui.spinner();
        if l.stage.is_empty() {
            ui.label(
                "Starting the engine (the first run imports OpenMDAO and takes a few seconds)...",
            );
        } else {
            ui.label(
                RichText::new(format!(
                    "Stage {} of {}: {}",
                    l.stage_index + 1,
                    l.stage_total.max(1),
                    l.stage
                ))
                .strong(),
            );
        }
    });
    if let Some((done, total)) = l.jobs {
        ui.add(
            egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                .text(format!("{done} of {total} jobs"))
                .animate(true),
        );
    }
    if let Some(o) = l.objective {
        ui.label(format!(
            "Evaluations: {}   current objective: {}",
            l.iterations,
            sci(o)
        ));
    }
    if let Some((ws, loading, w0, status)) = &l.design {
        let (wv, wu) = u.show(Dim::WingLoading, *ws);
        ui.label(format!("Design point so far ({status}): W/S {wv:.1} {wu}, loading {loading:.3}, takeoff mass {}", u.fmt(Dim::Mass, *w0)));
    }
    if l.best.len() > 1 {
        use egui_plot::{Line, PlotPoints};
        let pts: PlotPoints = l
            .best
            .iter()
            .enumerate()
            .map(|(i, v)| [i as f64, *v])
            .collect();
        crate::theme::gplot("mdo_trace")
            .height(120.0)
            .allow_zoom(false)
            .allow_drag(false)
            .allow_scroll(false)
            .show(ui, |p| p.line(Line::new("objective", pts)));
    }
}

fn badge(ui: &mut egui::Ui, text: &str, ok: bool) {
    let c = if ok { GREEN } else { RED };
    ui.label(
        RichText::new(format!(" {text} "))
            .color(Color32::WHITE)
            .background_color(c)
            .strong(),
    );
}

/// Save the run's files (the same set `acd mdo --out` writes). Desktop: pick a folder and write
/// them all. Browser: one download per file, since a page cannot write a folder.
fn save_buttons(r: &Value, state: &State, ui: &mut egui::Ui, u: UnitSystem) {
    #[cfg(any(windows, target_os = "macos", target_arch = "wasm32"))]
    let files = acd_mdo::outputs::files(r, &state.result_project, u);
    #[cfg(not(any(windows, target_os = "macos", target_arch = "wasm32")))]
    {
        // Linux and iOS builds have no file dialog (the browser build downloads instead).
        let _ = (r, state, ui, u);
    }
    #[cfg(any(windows, target_os = "macos", target_arch = "wasm32"))]
    ui.horizontal_wrapped(|ui| {
        ui.label("Save:");
        #[cfg(any(windows, target_os = "macos"))]
        if ui
            .button("Report and tables...")
            .on_hover_text("Writes mdo_report.html, mdo.json and the CSV tables into a folder.")
            .clicked()
        {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                for (name, text) in &files {
                    let _ = std::fs::write(dir.join(name), text);
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        for (name, text) in &files {
            let label = match name.as_str() {
                "mdo_report.html" => "Report (HTML)".to_string(),
                "mdo.json" => "Results (JSON)".to_string(),
                n => format!(
                    "{} (CSV)",
                    n.trim_start_matches("mdo_").trim_end_matches(".csv")
                ),
            };
            if ui.button(label).clicked() {
                crate::plat::web::download(name, text.clone().into_bytes());
            }
        }
    });
}

fn result_view(r: &Value, state: &State, ui: &mut egui::Ui, u: UnitSystem) {
    let axis = r
        .get("axis_label")
        .and_then(Value::as_str)
        .unwrap_or("T/W")
        .to_string();
    let status = r.get("status").and_then(Value::as_str).unwrap_or("?");
    ui.horizontal_wrapped(|ui| {
        ui.heading(&state.result_project);
        badge(ui, &status.to_uppercase(), status == "optimal");
        if let Some(k) = r.get("kkt") {
            badge(
                ui,
                if k.get("satisfied").and_then(Value::as_bool) == Some(true) {
                    "KKT satisfied"
                } else {
                    "KKT not satisfied"
                },
                k.get("satisfied").and_then(Value::as_bool) == Some(true),
            );
        }
        if let Some(d) = r.get("derivative_check") {
            let ok = d.get("ok").and_then(Value::as_bool) == Some(true);
            badge(
                ui,
                if ok {
                    "derivatives verified"
                } else {
                    "derivative mismatch"
                },
                ok,
            );
        }
        ui.label(format!("{:.1} s wall", state.result_seconds));
    });
    if r.get("engine").and_then(Value::as_str) == Some("native") {
        ui.label(RichText::new("Solved by the native Rust optimizer (no Python).").weak());
    } else if let Some(why) = r.get("native_fallback").and_then(Value::as_str) {
        ui.label(
            RichText::new(format!(
                "Ran on OpenMDAO: the native optimizer cannot do this yet ({why})."
            ))
            .weak(),
        );
    }
    save_buttons(r, state, ui, u);
    if let Some(t) = r.get("summary_text").and_then(Value::as_str) {
        egui::CollapsingHeader::new("Engine summary")
            .default_open(true)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(t).monospace().size(12.0))
                        .wrap_mode(egui::TextWrapMode::Wrap),
                );
            });
    }
    explain_section(r, ui);
    design_parity(r, ui, u, &axis);
    checks(r, ui);
    constraints_table(r, ui, u, &axis);
    sensitivity_chart(r, ui);
    multistart_view(r, ui);
    pareto_view(r, ui, u, &axis);
    parametric_view(r, ui, u, &axis);
    doe_view(r, ui, u);
}

/// Collapsible plain-words explanation of the result (deterministic, no external AI).
fn explain_section(r: &Value, ui: &mut egui::Ui) {
    egui::CollapsingHeader::new(RichText::new("Explain this result").strong())
        .id_salt("mdo_explain")
        .default_open(false)
        .show(ui, |ui| {
            let e = acd_core::explain_mdo::explain_mdo(r, None);
            ui.add(
                egui::Label::new(RichText::new(acd_core::explain_mdo::to_text(&e)).size(12.5))
                    .wrap_mode(egui::TextWrapMode::Wrap),
            );
        });
}

fn design_parity(r: &Value, ui: &mut egui::Ui, u: UnitSystem, axis: &str) {
    let Some(d) = r.get("design") else { return };
    ui.separator();
    // The native engine is the Rust solver, so there is nothing to compare it with.
    let native = r.get("engine").and_then(Value::as_str) == Some("native");
    ui.label(
        RichText::new(if native {
            "Optimum"
        } else {
            "Optimum vs the Rust solution"
        })
        .strong(),
    );
    let na = || -> String {
        if native {
            String::new()
        } else {
            "n/a".into()
        }
    };
    let rust = r.get("reference").and_then(|x| x.get("rust"));
    // Python reports `design.objective` as {name: value}; the native engine reports a blended
    // number there and lists the named values under `objective.values`.
    let (obj_name, obj_val) = d
        .get("objective")
        .and_then(Value::as_object)
        .and_then(|m| m.iter().next())
        .map(|(k, v)| (k.as_str(), v.as_f64().unwrap_or(f64::NAN)))
        .or_else(|| {
            let first = r.get("objective")?.get("values")?.as_array()?.first()?;
            Some((first.get("name")?.as_str()?, first.get("value")?.as_f64()?))
        })
        .unwrap_or(("takeoff_weight", f64::NAN));
    let ws = num(d, "ws").unwrap_or(f64::NAN);
    let loading = num(d, "loading").unwrap_or(f64::NAN);
    egui::Grid::new("parity")
        .striped(true)
        .num_columns(4)
        .spacing([18.0, 4.0])
        .show(ui, |ui| {
            let heads = if native {
                ["", "Native optimizer", "", ""]
            } else {
                ["", "OpenMDAO", "Rust", "difference"]
            };
            for h in heads {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            let rust_obj = rust.and_then(|x| num(x, "objective"));
            let rel = |a: f64, b: Option<f64>| {
                b.map_or(String::new(), |b| {
                    format!("{:+.2e}", (a - b) / b.abs().max(1e-30))
                })
            };
            ui.label(format!("Minimum {}", objective_label(obj_name)));
            ui.label(fmt_objective(obj_name, obj_val, u, axis));
            ui.label(rust_obj.map_or(na(), |v| fmt_objective(obj_name, v, u, axis)));
            ui.label(rel(obj_val, rust_obj));
            ui.end_row();
            let rust_ws = rust.and_then(|x| num(x, "ws"));
            ui.label("Wing loading W/S");
            ui.label(u.fmt(Dim::WingLoading, ws));
            ui.label(rust_ws.map_or(na(), |v| u.fmt(Dim::WingLoading, v)));
            ui.label(rel(ws, rust_ws));
            ui.end_row();
            let rust_l = rust.and_then(|x| num(x, "loading"));
            let (lk, label) = crate::tab_diagram::shown_loading(axis, u);
            ui.label(label);
            ui.label(format!("{:.4}", loading * lk));
            ui.label(rust_l.map_or(na(), |v| format!("{:.4}", v * lk)));
            ui.label(rel(loading, rust_l));
            ui.end_row();
            for (label, key, dim) in [
                ("Wing area", "wing_area", Dim::Area),
                ("Fuel", "fuel", Dim::Mass),
                ("Empty weight", "empty", Dim::Mass),
                ("Payload", "payload", Dim::Mass),
            ] {
                if let Some(v) = num(d, key) {
                    ui.label(label);
                    ui.label(u.fmt(dim, v));
                    ui.label("");
                    ui.label("");
                    ui.end_row();
                }
            }
        });
    if let Some(x) = r.get("reference") {
        if x.get("available").and_then(Value::as_bool) == Some(true) {
            let p = x.get("physics_parity");
            ui.label(
                RichText::new(format!(
                    "Physics parity (Python vs Rust model at the Rust point): objective {} rel., required {} rel.; optimum improvement over Rust {}",
                    p.and_then(|p| num(p, "objective_rel_diff")).map_or("?".into(), sci),
                    p.and_then(|p| num(p, "required_loading_rel_diff")).map_or("?".into(), sci),
                    num(x, "objective_rel_improvement").map_or("?".into(), sci),
                ))
                .small(),
            );
        } else {
            ui.label(
                RichText::new(
                    "No Rust reference available (the project has no feasible Rust design point).",
                )
                .small(),
            );
        }
    }
}

fn checks(r: &Value, ui: &mut egui::Ui) {
    ui.add_space(4.0);
    ui.vertical(|ui| {
        if let Some(k) = r.get("kkt") {
            ui.label(format!(
                "KKT: stationarity {}, complementarity {}, max violation {}",
                num(k, "stationarity").map_or("?".into(), sci),
                num(k, "complementarity").map_or("?".into(), sci),
                num(k, "max_violation").map_or("?".into(), sci)
            ));
        }
        if let Some(d) = r.get("derivative_check") {
            ui.label(format!(
                "Derivatives vs {}: max rel. error {} over {} pairs (worst: {})",
                d.get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("finite difference"),
                num(d, "max_relative_error").map_or("?".into(), sci),
                d.get("pairs").and_then(Value::as_u64).unwrap_or(0),
                d.get("worst").and_then(Value::as_str).unwrap_or("?")
            ));
        }
        if let Some(s) = r.get("solver") {
            ui.label(format!(
                "Solver: {} iterations, {}",
                s.get("iterations").and_then(Value::as_u64).unwrap_or(0),
                if s.get("success").and_then(Value::as_bool) == Some(true) {
                    "converged"
                } else {
                    "not converged"
                }
            ));
        }
    });
}

fn constraints_table(r: &Value, ui: &mut egui::Ui, u: UnitSystem, axis: &str) {
    let Some(rows) = r.get("constraints").and_then(Value::as_array) else {
        return;
    };
    ui.separator();
    ui.label(RichText::new("Constraints, active set and Lagrange multipliers").strong());
    egui::Grid::new("cons")
        .striped(true)
        .num_columns(5)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for h in [
                "Constraint",
                "Limit",
                "Margin",
                "Multiplier (lambda)",
                "Status",
            ] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for c in rows {
                let active = c.get("active").and_then(Value::as_bool) == Some(true);
                let name = c.get("name").and_then(Value::as_str).unwrap_or("?");
                let limit = if let Some(v) = num(c, "required") {
                    let (k, label) = crate::tab_diagram::shown_loading(axis, u);
                    format!("{label} >= {:.4}", v * k)
                } else if let Some(v) = num(c, "ws_max") {
                    format!("W/S <= {}", u.fmt(Dim::WingLoading, v))
                } else if let Some(v) = num(c, "limit") {
                    format!("{v:.4}")
                } else {
                    String::new()
                };
                let t = |s: String| {
                    if active {
                        RichText::new(s).strong()
                    } else {
                        RichText::new(s)
                    }
                };
                ui.label(t(name.to_string()));
                ui.label(limit);
                ui.label(num(c, "margin_percent").map_or(String::new(), |m| format!("{m:+.1} %")));
                ui.label(num(c, "multiplier").map_or(String::new(), |m| {
                    if m == 0.0 {
                        "0".into()
                    } else {
                        sci(m)
                    }
                }));
                if active {
                    ui.colored_label(AMBER, "ACTIVE");
                } else {
                    ui.label("slack");
                }
                ui.end_row();
            }
        });
}

fn sensitivity_chart(r: &Value, ui: &mut egui::Ui) {
    let top = top_sensitivities(r, 12);
    if top.is_empty() {
        return;
    }
    ui.separator();
    ui.label(RichText::new("Post-optimal sensitivities").strong());
    ui.label(RichText::new("Elasticity: percent change of the optimum objective per percent change of the input (envelope theorem, no re-optimization).").small());
    let max = top.iter().map(|t| t.1.abs()).fold(1e-12, f64::max);
    let label_w = 190.0;
    for (label, e, d) in &top {
        ui.horizontal(|ui| {
            ui.add_sized([label_w, 16.0], egui::Label::new(label.as_str()).truncate());
            let w = (ui.available_width() - 150.0).clamp(80.0, 420.0);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
            let p = ui.painter_at(rect);
            let mid = rect.center().x;
            let half = rect.width() / 2.0;
            let len = (e.abs() / max) as f32 * half;
            let bar = if *e >= 0.0 {
                egui::Rect::from_min_max(
                    egui::pos2(mid, rect.top() + 2.0),
                    egui::pos2(mid + len, rect.bottom() - 2.0),
                )
            } else {
                egui::Rect::from_min_max(
                    egui::pos2(mid - len, rect.top() + 2.0),
                    egui::pos2(mid, rect.bottom() - 2.0),
                )
            };
            p.rect_filled(
                bar,
                2.0,
                if *e >= 0.0 {
                    BLUE
                } else {
                    Color32::from_rgb(242, 142, 43)
                },
            );
            p.line_segment(
                [egui::pos2(mid, rect.top()), egui::pos2(mid, rect.bottom())],
                egui::Stroke::new(1.0_f32, Color32::GRAY),
            );
            resp.on_hover_text(format!(
                "{label}\nelasticity {e:+.4}\nd(objective)/d(input) = {}",
                sci(*d)
            ));
            ui.label(format!("{e:+.3}"));
        });
    }
}

fn multistart_view(r: &Value, ui: &mut egui::Ui) {
    let Some(m) = r.get("multistart") else { return };
    ui.separator();
    ui.label(RichText::new("Multistart").strong());
    ui.label(format!(
        "{} starts, {} feasible, {} distinct optimum(s), objective spread {} ({} worker process(es))",
        m.get("starts").and_then(Value::as_u64).unwrap_or(0),
        m.get("feasible").and_then(Value::as_u64).unwrap_or(0),
        m.get("distinct_optima").and_then(Value::as_u64).unwrap_or(0),
        num(m, "spread").map_or("?".into(), sci),
        m.get("workers").and_then(Value::as_u64).unwrap_or(1)
    ));
}

fn pareto_view(r: &Value, ui: &mut egui::Ui, u: UnitSystem, axis: &str) {
    let Some(front) = r.get("pareto") else { return };
    let rows = front.get("points").and_then(Value::as_array);
    let Some(rows) = rows.filter(|a| !a.is_empty()) else {
        return;
    };
    let keys: Vec<String> = front
        .get("objectives")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|k| k.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    ui.separator();
    ui.label(RichText::new("Pareto front").strong());
    if keys.len() == 2 {
        let disp = |k: &str, v: f64| -> f64 {
            match objective_dim(k) {
                Some(d) => u.show(d, v).0,
                None if k == "cost" => v / 1.0e6,
                None if axis.starts_with('T') => u.show(Dim::Force, v).0,
                None => v / 1000.0,
            }
        };
        let pts: Vec<[f64; 2]> = rows
            .iter()
            .filter(|x| x.get("feasible").and_then(Value::as_bool) == Some(true))
            .filter_map(|x| {
                Some([
                    disp(&keys[0], num(x, &keys[0])?),
                    disp(&keys[1], num(x, &keys[1])?),
                ])
            })
            .collect();
        crate::touch::plot_nav(crate::theme::gplot("mdo_pareto_plot"), ui.ctx(), true)
            .height(220.0)
            .x_axis_label(objective_label(&keys[0]).to_string())
            .y_axis_label(objective_label(&keys[1]).to_string())
            .show(ui, |pu| {
                crate::touch::plot_pan(pu);
                pu.line(Line::new("front", PlotPoints::from(pts.clone())).color(BLUE));
                pu.points(
                    Points::new("points", PlotPoints::from(pts))
                        .radius(4.0_f32)
                        .color(BLUE),
                );
            });
    }
    egui::Grid::new("pareto_tbl")
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for k in &keys {
                ui.label(RichText::new(objective_label(k)).strong());
            }
            ui.label(RichText::new("W/S").strong());
            let label = crate::tab_diagram::shown_loading(axis, u).1;
            ui.label(RichText::new(label).strong());
            ui.label(RichText::new("feasible").strong());
            ui.end_row();
            for x in rows {
                for k in &keys {
                    ui.label(num(x, k).map_or(String::new(), |v| fmt_objective(k, v, u, axis)));
                }
                ui.label(num(x, "ws").map_or(String::new(), |v| u.fmt(Dim::WingLoading, v)));
                let lk = crate::tab_diagram::loading_factor(axis, u);
                ui.label(num(x, "loading").map_or(String::new(), |v| format!("{:.4}", v * lk)));
                ui.label(
                    if x.get("feasible").and_then(Value::as_bool) == Some(true) {
                        "yes"
                    } else {
                        "no"
                    },
                );
                ui.end_row();
            }
        });
}

const DOE_METHODS: [(&str, &str); 4] = [
    ("lhs", "Latin hypercube"),
    ("sobol", "Sobol sequence"),
    ("random", "Random"),
    ("grid", "Full grid"),
];

/// Design-of-experiments results: scatter of objective against wing loading, ranked main effects, best sample.
fn doe_view(r: &Value, ui: &mut egui::Ui, u: UnitSystem) {
    let Some(d) = r.get("doe") else { return };
    let rows = d.get("rows").and_then(Value::as_array);
    let Some(rows) = rows.filter(|a| !a.is_empty()) else {
        return;
    };
    ui.separator();
    ui.label(RichText::new("Design of experiments").strong());
    ui.label(format!(
        "{} samples ({}), {} feasible",
        rows.len(),
        d.get("method").and_then(Value::as_str).unwrap_or(""),
        d.get("feasible").and_then(Value::as_u64).unwrap_or(0)
    ));
    let pts = |feasible: bool| -> Vec<[f64; 2]> {
        rows.iter()
            .filter(|x| x.get("feasible").and_then(Value::as_bool) == Some(feasible))
            .filter_map(|x| {
                let ws = x.get("x")?.get("ws")?.as_f64()?;
                Some([
                    u.show(Dim::WingLoading, ws).0,
                    u.show(Dim::Mass, x.get("w0")?.as_f64()?).0,
                ])
            })
            .collect()
    };
    crate::touch::plot_nav(crate::theme::gplot("mdo_doe_plot"), ui.ctx(), true)
        .height(220.0)
        .legend(egui_plot::Legend::default())
        .x_axis_label(format!(
            "Wing loading ({})",
            u.show(Dim::WingLoading, 1.0).1
        ))
        .y_axis_label(format!("Takeoff weight ({})", u.show(Dim::Mass, 1.0).1))
        .show(ui, |pu| {
            crate::touch::plot_pan(pu);
            pu.points(
                Points::new("feasible", PlotPoints::from(pts(true)))
                    .radius(3.5_f32)
                    .color(BLUE),
            );
            pu.points(
                Points::new(
                    "infeasible (violates a constraint)",
                    PlotPoints::from(pts(false)),
                )
                .radius(2.5_f32)
                .color(AMBER),
            );
        });
    if let Some(eff) = d
        .get("effects")
        .and_then(Value::as_array)
        .filter(|e| !e.is_empty())
    {
        ui.label(
            RichText::new("Main effects on the objective (standardized, largest first)").strong(),
        );
        egui::Grid::new("doe_effects")
            .striped(true)
            .spacing([16.0, 3.0])
            .show(ui, |ui| {
                for e in eff {
                    let name = e.get("param").and_then(Value::as_str).unwrap_or("");
                    let v = num(e, "standardized_effect").unwrap_or(0.0);
                    ui.label(name);
                    ui.add(egui::ProgressBar::new(v.abs().min(1.0) as f32).desired_width(160.0));
                    ui.label(format!("{v:+.2}"));
                    ui.end_row();
                }
            });
    }
}

fn parametric_view(r: &Value, ui: &mut egui::Ui, u: UnitSystem, axis: &str) {
    let Some(studies) = r.get("parametric").and_then(Value::as_array) else {
        return;
    };
    for (si, s) in studies.iter().enumerate() {
        let label = s
            .get("label")
            .and_then(Value::as_str)
            .or_else(|| s.get("param").and_then(Value::as_str))
            .unwrap_or("parameter");
        ui.separator();
        ui.label(RichText::new(format!("Parametric study: {label}")).strong());
        let Some(rows) = s.get("rows").and_then(Value::as_array) else {
            continue;
        };
        let has_doe = rows.iter().any(|x| x.get("doe").is_some());
        egui::Grid::new(("param_tbl", si))
            .striped(true)
            .spacing([16.0, 3.0])
            .show(ui, |ui| {
                for h in [
                    "value",
                    "optimum",
                    "W/S",
                    crate::tab_diagram::shown_loading(axis, u).1,
                    "active constraints",
                    "feasible",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                if has_doe {
                    ui.label(RichText::new("DOE feasible").strong());
                    ui.label(RichText::new("DOE best").strong());
                }
                ui.end_row();
                for x in rows {
                    ui.label(num(x, "value").map_or(String::new(), |v| format!("{v:.5}")));
                    let (k, v) = x
                        .get("objective")
                        .and_then(Value::as_object)
                        .and_then(|m| m.iter().next())
                        .map_or(("takeoff_weight", f64::NAN), |(k, v)| {
                            (k.as_str(), v.as_f64().unwrap_or(f64::NAN))
                        });
                    ui.label(fmt_objective(k, v, u, axis));
                    ui.label(num(x, "ws").map_or(String::new(), |v| u.fmt(Dim::WingLoading, v)));
                    let lk = crate::tab_diagram::loading_factor(axis, u);
                    ui.label(num(x, "loading").map_or(String::new(), |v| format!("{:.4}", v * lk)));
                    ui.label(active_text(x.get("active")));
                    ui.label(
                        if x.get("feasible").and_then(Value::as_bool) == Some(true) {
                            "yes"
                        } else {
                            "no"
                        },
                    );
                    if has_doe {
                        let d = x.get("doe");
                        ui.label(d.map_or(String::new(), |d| {
                            format!(
                                "{}/{}",
                                d.get("feasible").and_then(Value::as_u64).unwrap_or(0),
                                d.get("samples").and_then(Value::as_u64).unwrap_or(0)
                            )
                        }));
                        ui.label(
                            d.and_then(|d| d.get("best"))
                                .and_then(Value::as_object)
                                .and_then(|m| m.iter().next())
                                .map_or("none feasible".to_string(), |(k, v)| {
                                    fmt_objective(k, v.as_f64().unwrap_or(f64::NAN), u, axis)
                                }),
                        );
                    }
                    ui.end_row();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_contain_only_known_keys_and_optional_studies() {
        let mut s = State::default();
        let o = s.options_json();
        assert_eq!(o["optimizer"], "SLSQP");
        assert_eq!(o["engine"], "python");
        s.engine_mode = 1;
        assert_eq!(s.options_json()["engine"], "native");
        s.engine_mode = 0;
        assert_eq!(o["multistart"], 0);
        assert!(
            o.get("pareto").is_none() && o.get("parametric").is_none() && o.get("doe").is_none()
        );
        s.doe = true;
        s.doe_method = 1;
        assert_eq!(s.options_json()["doe"]["method"], "sobol");
        s.doe_params.push((0, 0.02, 0.03));
        assert_eq!(
            s.options_json()["doe"]["parameters"][0]["param"],
            "aero.cd0"
        );
        s.doe = false;
        s.pareto = true;
        s.study = true;
        s.optimizer = 1;
        s.tol_exp = -8.0;
        let o = s.options_json();
        // Desktop tests: the browser build forces SLSQP (`native_only`).
        assert_eq!(
            o["optimizer"],
            if crate::plat::native_only() {
                "SLSQP"
            } else {
                "COBYLA"
            }
        );
        assert!((o["tol"].as_f64().unwrap() - 1e-8).abs() < 1e-20);
        assert_eq!(o["pareto"]["objectives"][1], "installed");
        assert_eq!(o["parametric"][0]["param"], "aero.cd0");
        s.pareto_b = s.pareto_a;
        assert!(s.options_json().get("pareto").is_none());
    }

    #[test]
    fn doe_view_renders_real_engine_output() {
        let r = json!({"doe": {"method": "lhs", "feasible": 1, "rows": [
            {"x": {"ws": 3000.0, "loading": 0.8}, "w0": 9000.0, "feasible": true},
            {"x": {"ws": 5000.0, "loading": 0.5}, "w0": null, "feasible": false}],
            "effects": [{"param": "ws", "standardized_effect": -0.6, "correlation": -0.6}]}});
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |c| {
            egui::CentralPanel::default().show(c, |ui| doe_view(&r, ui, UnitSystem::Si));
        });
    }

    #[test]
    fn parametric_view_renders_doe_columns() {
        let r = json!({"parametric": [{"param": "aero.cd0", "rows": [
            {"value": 0.02, "objective": {"takeoff_weight": 9000.0}, "ws": 3000.0, "loading": 0.8,
             "active": [], "feasible": true, "doe": {"samples": 12, "feasible": 4, "best": {"takeoff_weight": 9500.0}}},
            {"value": 0.03, "objective": {"takeoff_weight": 9900.0}, "ws": 3000.0, "loading": 0.8,
             "active": [], "feasible": true, "doe": {"samples": 12, "feasible": 0, "best": null}}]}]});
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |c| {
            egui::CentralPanel::default()
                .show(c, |ui| parametric_view(&r, ui, UnitSystem::Si, "T/W"));
        });
    }

    #[test]
    fn sensitivities_sorted_by_abs_elasticity() {
        let r = json!({"sensitivities": [
            {"label": "a", "elasticity": 0.1, "derivative": 1.0},
            {"label": "b", "elasticity": -2.5, "derivative": -3.0},
            {"param": "c", "elasticity": 1.0},
            {"label": "bad", "elasticity": null},
        ]});
        let t = top_sensitivities(&r, 2);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].0, "b");
        assert_eq!(t[1].0, "c");
        assert!(top_sensitivities(&json!({}), 5).is_empty());
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(sci(0.0), "0");
        assert_eq!(sci(1.5e-9), "1.50e-9");
        assert_eq!(sci(0.25), "0.2500");
        assert_eq!(
            fmt_objective("takeoff_weight", 1000.0, UnitSystem::Si, "T/W"),
            "1000.0 kg"
        );
        assert_eq!(
            fmt_objective("installed", 20000.0, UnitSystem::Si, "P/W"),
            "20.0 kW"
        );
        assert_eq!(active_text(Some(&json!(["a", "b"]))), "a, b");
        assert_eq!(active_text(None), "");
    }

    #[test]
    fn stale_generations_are_dropped() {
        let ctx = egui::Context::default();
        let mut s = State {
            generation: 2,
            running: true,
            ..State::default()
        };
        s.tx.send(Msg::Run {
            generation: 1,
            result: Ok(json!({})),
            seconds: 1.0,
        })
        .unwrap();
        s.poll(&ctx);
        assert!(s.running && s.result.is_none());
        s.tx.send(Msg::Run {
            generation: 2,
            result: Err("boom".into()),
            seconds: 1.0,
        })
        .unwrap();
        s.poll(&ctx);
        assert!(!s.running && matches!(s.result, Some(Err(_))));
        s.cancel();
        assert_eq!(s.generation, 3);
    }
}

#[cfg(test)]
mod blend_tests {
    use super::*;

    #[test]
    fn single_objective_by_default_and_blend_when_weighted() {
        let mut s = State {
            objective: 5,
            ..State::default()
        };
        assert_eq!(s.objective_json(), json!("cost"));
        s.blend = true;
        assert_eq!(s.objective_json(), json!("cost"), "no weights falls back");
        s.blend_weights[0] = 1.0;
        s.blend_weights[5] = 0.5;
        assert_eq!(
            s.objective_json(),
            json!({"takeoff_weight": 1.0, "cost": 0.5})
        );
    }

    #[test]
    fn cost_is_shown_in_millions_of_dollars() {
        assert_eq!(
            fmt_objective("cost", 45.5e6, UnitSystem::Imperial, "T/W"),
            "$45.50 M"
        );
    }
}
