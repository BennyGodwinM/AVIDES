//! Uncertainty tab: distribution editor, background Monte Carlo / Latin hypercube study with
//! progress and cancel, histograms, a tornado of contributions, the probability-of-feasibility map
//! over (W/S, T/W) and the robust design point. The engine is the `acd-uncertainty` crate.

use crate::{help, theme, Ctx};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use acd_uncertainty::dist::Family;
use acd_uncertainty::model::available_parameters;
use acd_uncertainty::presets::{self, PRESETS};
use acd_uncertainty::spec::{InputSpec, RobustObjective, Sampling, Spread, UncertaintySpec};
use acd_uncertainty::study::{Envelope, Heatmap};
use acd_uncertainty::{Progress, RobustResult, RunOptions, StudyResult};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Bar, BarChart, Line, LineStyle, PlotImage, PlotPoint, PlotPoints, Points, VLine};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{mpsc, Arc, Mutex};
use web_time::{Duration, Instant};

static LAST: Mutex<Option<Arc<StudyResult>>> = Mutex::new(None);

/// The most recent finished study (used by the Diagram tab's uncertainty overlay).
pub fn last_study() -> Option<Arc<StudyResult>> {
    LAST.lock().ok().and_then(|g| g.clone())
}

/// What the tab asks the application to do.
pub enum Action {
    /// Store the working `[uncertainty]` table in the project (so saving the project keeps it).
    SetSpec(UncertaintySpec),
}

enum Msg {
    Study(u64, Box<Result<StudyResult, String>>),
    Robust(u64, Box<Result<RobustResult, String>>),
}

struct Running {
    progress: Arc<Progress>,
    started: Instant,
}

pub struct State {
    spec: UncertaintySpec,
    /// `[uncertainty]` of the project the spec was last synchronised with.
    seen: Option<toml::Value>,
    custom_point: bool,
    /// Custom design point: W/S in display units and the loading.
    point_ws: f64,
    point_loading: f64,
    want_sobol: bool,
    generation: u64,
    running: Option<Running>,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    study: Option<Arc<StudyResult>>,
    study_sig: u64,
    study_secs: f64,
    robust: Option<RobustResult>,
    robust_sig: u64,
    error: Option<String>,
    metric: usize,
    filter: String,
    corr_a: usize,
    corr_b: usize,
    corr_rho: f64,
    params: Vec<(String, f64)>,
    params_sig: u64,
    heat: Option<(u64, egui::TextureHandle)>,
    pending: Option<Action>,
    autorun: bool,
    /// Screenshots: start the robust search right after the first study.
    autorobust: bool,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        State {
            spec: UncertaintySpec::default(),
            seen: None,
            custom_point: false,
            point_ws: 0.0,
            point_loading: 0.0,
            want_sobol: false,
            generation: 0,
            running: None,
            tx,
            rx,
            study: None,
            study_sig: 0,
            study_secs: 0.0,
            robust: None,
            robust_sig: 0,
            error: None,
            metric: 0,
            filter: String::new(),
            corr_a: 0,
            corr_b: 1,
            corr_rho: 0.5,
            params: Vec::new(),
            params_sig: 0,
            heat: None,
            pending: None,
            autorun: std::env::var_os("ACD_UI_UNCERTAINTY_AUTORUN").is_some(),
            autorobust: std::env::var("ACD_UI_UNCERTAINTY_AUTORUN").is_ok_and(|v| v == "robust"),
        }
    }
}

const METRICS: [&str; 5] = [
    "Takeoff mass (minimum-mass design)",
    "Mass of the fixed design",
    "Fuel mass",
    "Design loading",
    "Design wing loading",
];

fn project_sig(p: &Project) -> u64 {
    let mut q = p.clone();
    q.uncertainty = None;
    crate::sig::project_hash(&q)
}

fn run_sig(psig: u64, spec: &UncertaintySpec, point: Option<(f64, f64)>, sobol: bool) -> u64 {
    let mut h = DefaultHasher::new();
    psig.hash(&mut h);
    toml::to_string(spec).unwrap_or_default().hash(&mut h);
    if let Some((a, b)) = point {
        a.to_bits().hash(&mut h);
        b.to_bits().hash(&mut h);
    }
    sobol.hash(&mut h);
    h.finish()
}

fn heat_color(p: f64) -> Color32 {
    let lerp = |a: [f32; 3], b: [f32; 3], t: f32| {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    let (red, amber, green) = (
        [200.0, 60.0, 60.0],
        [240.0, 180.0, 40.0],
        [60.0, 190.0, 120.0],
    );
    let p = p.clamp(0.0, 1.0) as f32;
    let c = if p < 0.5 {
        lerp(red, amber, p * 2.0)
    } else {
        lerp(amber, green, (p - 0.5) * 2.0)
    };
    Color32::from_rgba_unmultiplied(c[0] as u8, c[1] as u8, c[2] as u8, (70.0 + 150.0 * p) as u8)
}

fn heat_image(h: &Heatmap) -> egui::ColorImage {
    let (w, hh) = (h.ws.len(), h.loading.len());
    let mut px = vec![Color32::TRANSPARENT; w * hh];
    for i in 0..hh {
        for j in 0..w {
            // Image rows run top to bottom, loading runs bottom to top.
            px[(hh - 1 - i) * w + j] = heat_color(h.p[i * w + j]);
        }
    }
    egui::ColorImage {
        size: [w, hh],
        source_size: egui::vec2(w as f32, hh as f32),
        pixels: px,
    }
}

fn nearest(grid: &[f64], x: f64) -> usize {
    grid.iter()
        .enumerate()
        .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
        .map_or(0, |(i, _)| i)
}

fn spawn(
    state: &mut State,
    project: Project,
    spec: UncertaintySpec,
    point: Option<(f64, f64)>,
    robust_only: bool,
    egui_ctx: egui::Context,
) {
    state.generation += 1;
    let generation = state.generation;
    let progress = Progress::new();
    state.running = Some(Running {
        progress: progress.clone(),
        started: Instant::now(),
    });
    state.error = None;
    let sobol = state.want_sobol && spec.correlations.is_empty();
    let tx = state.tx.clone();
    crate::plat::spawn("uncertainty", move || {
        let opts = RunOptions {
            design_point: point,
            sobol,
            keep_raw: true,
            ..Default::default()
        };
        if robust_only {
            let r = acd_uncertainty::find_robust(&project, &spec, &opts, Some(&progress))
                .map_err(|e| e.to_string());
            let _ = tx.send(Msg::Robust(generation, Box::new(r)));
        } else {
            let r = acd_uncertainty::run(&project, &spec, &opts, Some(&progress))
                .map_err(|e| e.to_string());
            let _ = tx.send(Msg::Study(generation, Box::new(r)));
        }
        egui_ctx.request_repaint();
    });
}

fn poll(state: &mut State, ctx: &Ctx, psig: u64) {
    while let Ok(m) = state.rx.try_recv() {
        match m {
            Msg::Study(g, r) if g == state.generation => {
                let secs = state
                    .running
                    .take()
                    .map_or(0.0, |r| r.started.elapsed().as_secs_f64());
                match *r {
                    Ok(s) => {
                        let s = Arc::new(s);
                        if let Ok(mut l) = LAST.lock() {
                            *l = Some(s.clone());
                        }
                        state.study_secs = secs;
                        state.study_sig = run_sig(
                            psig,
                            &state.spec,
                            current_point(state, ctx),
                            state.want_sobol,
                        );
                        state.study = Some(s);
                        state.heat = None;
                    }
                    Err(e) if e == "cancelled" => state.error = Some("Run cancelled.".into()),
                    Err(e) => state.error = Some(e),
                }
            }
            Msg::Robust(g, r) if g == state.generation => {
                state.running = None;
                match *r {
                    Ok(r) => {
                        state.robust_sig = run_sig(psig, &state.spec, None, false);
                        state.robust = Some(r);
                    }
                    Err(e) if e == "cancelled" => state.error = Some("Run cancelled.".into()),
                    Err(e) => state.error = Some(e),
                }
            }
            _ => {}
        }
    }
}

/// The fixed design point in SI, when the user chose one.
fn current_point(state: &State, ctx: &Ctx) -> Option<(f64, f64)> {
    if state.custom_point && state.point_ws > 0.0 && state.point_loading > 0.0 {
        let k = ctx.units.show(Dim::WingLoading, 1.0).0;
        Some((state.point_ws / k, state.point_loading))
    } else {
        None
    }
}

fn sync_spec(state: &mut State, ctx: &Ctx) {
    // Only re-read the spec when the project's own `[uncertainty]` table changed (a different
    // project was opened, or a run stored the spec). Unsaved edits in the tab must survive.
    if state.seen.as_ref() == ctx.project.uncertainty.as_ref() {
        return;
    }
    match UncertaintySpec::from_project(ctx.project) {
        Ok(Some(s)) => {
            state.spec = s;
            state.error = None;
        }
        Ok(None) => state.spec = UncertaintySpec::default(),
        Err(e) => state.error = Some(e.to_string()),
    }
    state.seen = ctx.project.uncertainty.clone();
    if let Some(dp) = &state.spec.design_point {
        let k = ctx.units.show(Dim::WingLoading, 1.0).0;
        state.custom_point = true;
        state.point_ws = dp.ws.0 * k;
        state.point_loading = dp.loading;
    }
}

pub fn show(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) -> Option<Action> {
    let psig = project_sig(ctx.project);
    if psig != state.params_sig || state.params.is_empty() {
        state.params = available_parameters(ctx.project);
        state.params_sig = psig;
    }
    sync_spec(state, ctx);
    poll(state, ctx, psig);
    let Some(sol) = ctx.solution else {
        ui.label("Waiting for the first solve.");
        return None;
    };
    let p = theme::pal(ui.ctx());
    let point = current_point(state, ctx);
    let sig = run_sig(psig, &state.spec, point, state.want_sobol);
    let stale = state.study.is_some() && state.study_sig != sig;

    if state.autorun && state.study.is_none() && state.running.is_none() {
        state.autorun = false;
        if state.spec.inputs.is_empty() {
            state.spec.inputs = presets::default_inputs(ctx.project);
        }
        run_clicked(state, ctx, point);
    }

    if state.autorobust && state.study.is_some() && state.running.is_none() {
        state.autorobust = false;
        let spec = state.spec.clone();
        spawn(
            state,
            ctx.project.clone(),
            spec,
            None,
            true,
            ctx.egui.clone(),
        );
    }
    toolbar(state, ui, ctx, sig, stale, point);
    ui.add_space(4.0);
    if let Some(e) = state.error.clone() {
        ui.colored_label(p.bad, e);
    }

    let avail = ui.available_size();
    let left_w = (avail.x * 0.34).clamp(340.0, 440.0);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(left_w, avail.y),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("unc-left")
                    .auto_shrink([false, false])
                    .show(ui, |ui| editor(state, ui, ctx, sol));
            },
        );
        ui.separator();
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), avail.y),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("unc-right")
                    .auto_shrink([false, false])
                    .show(ui, |ui| results(state, ui, ctx, stale));
            },
        );
    });
    let a = state.pending.take();
    if let Some(Action::SetSpec(s)) = &a {
        state.seen = toml::Value::try_from(s).ok();
    }
    a
}

fn run_clicked(state: &mut State, ctx: &Ctx, point: Option<(f64, f64)>) {
    let mut spec = state.spec.clone();
    spec.design_point = point.map(|(ws, l)| acd_uncertainty::DesignPointSpec {
        ws: acd_core::units::Qty(ws),
        loading: l,
    });
    if let Err(e) = spec.validate() {
        state.error = Some(e.to_string());
        return;
    }
    state.pending = Some(Action::SetSpec(spec.clone()));
    spawn(
        state,
        ctx.project.clone(),
        spec,
        point,
        false,
        ctx.egui.clone(),
    );
}

fn toolbar(
    state: &mut State,
    ui: &mut egui::Ui,
    ctx: &Ctx,
    _sig: u64,
    stale: bool,
    point: Option<(f64, f64)>,
) {
    ui.horizontal_wrapped(|ui| {
        let busy = state.running.is_some();
        let no_inputs = state.spec.inputs.is_empty();
        if ui
            .add_enabled(
                !busy && !no_inputs,
                egui::Button::new(RichText::new("Run study").strong()),
            )
            .on_hover_text("Sample every input, solve each sample and summarise")
            .clicked()
        {
            run_clicked(state, ctx, point);
        }
        if ui
            .add_enabled(!busy && !no_inputs, egui::Button::new("Find robust point"))
            .on_hover_text(
                "The (W/S, T/W) that meets the reliability target at the lowest robust mass",
            )
            .clicked()
        {
            let spec = state.spec.clone();
            if let Err(e) = spec.validate() {
                state.error = Some(e.to_string());
            } else {
                state.pending = Some(Action::SetSpec(spec.clone()));
                spawn(
                    state,
                    ctx.project.clone(),
                    spec,
                    None,
                    true,
                    ctx.egui.clone(),
                );
            }
        }
        if let Some(r) = &state.running {
            let f = r.progress.fraction();
            ui.add(egui::ProgressBar::new(f).desired_width(200.0).text(format!(
                "{} {:.0} %",
                r.progress.stage(),
                f * 100.0
            )));
            if ui.button("Cancel").clicked() {
                r.progress.request_cancel();
            }
            ctx.egui.request_repaint_after(Duration::from_millis(60));
        } else if state.study.is_some() {
            let txt = if stale {
                "out of date: inputs changed since the last run"
            } else {
                "up to date"
            };
            ui.label(
                RichText::new(format!(
                    "{} samples, {:.1} s, {txt}",
                    state.study.as_ref().map_or(0, |s| s.samples),
                    state.study_secs
                ))
                .small()
                .weak(),
            );
        }
        help::tip(ui, "uncertainty.overview");
    });
}

fn editor(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx, sol: &acd_core::Solution) {
    let p = theme::pal(ui.ctx());
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, "Study");
        egui::Grid::new("unc-study")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                help::labelled(ui, "Samples", "uncertainty.sampling");
                let mut n = state.spec.samples as f64;
                if ui
                    .add(
                        egui::DragValue::new(&mut n)
                            .range(100.0..=200_000.0)
                            .speed(50.0),
                    )
                    .changed()
                {
                    state.spec.samples = n as usize;
                }
                ui.end_row();
                ui.label("Sampling");
                egui::ComboBox::from_id_salt("unc-sampling")
                    .selected_text(state.spec.sampling.label())
                    .show_ui(ui, |ui| {
                        for s in [Sampling::Lhs, Sampling::MonteCarlo] {
                            ui.selectable_value(&mut state.spec.sampling, s, s.label());
                        }
                    });
                ui.end_row();
                ui.label("Seed");
                ui.add(egui::DragValue::new(&mut state.spec.seed));
                ui.end_row();
                help::labelled(ui, "Reliability target", "uncertainty.reliability");
                let mut r = state.spec.reliability * 100.0;
                if ui
                    .add(
                        egui::DragValue::new(&mut r)
                            .range(50.0..=99.9)
                            .speed(0.2)
                            .suffix(" %"),
                    )
                    .changed()
                {
                    state.spec.reliability = r / 100.0;
                }
                ui.end_row();
                help::labelled(ui, "Robust objective", "uncertainty.robust");
                let label = state.spec.robust_objective.label();
                egui::ComboBox::from_id_salt("unc-robobj")
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut state.spec.robust_objective,
                            RobustObjective::Mean,
                            "expected mass",
                        );
                        if ui
                            .selectable_label(
                                matches!(
                                    state.spec.robust_objective,
                                    RobustObjective::MeanKSigma { .. }
                                ),
                                "mean + k sigma",
                            )
                            .clicked()
                        {
                            state.spec.robust_objective = RobustObjective::MeanKSigma { k: 1.0 };
                        }
                        if ui
                            .selectable_label(
                                matches!(
                                    state.spec.robust_objective,
                                    RobustObjective::Percentile { .. }
                                ),
                                "percentile of mass",
                            )
                            .clicked()
                        {
                            state.spec.robust_objective = RobustObjective::Percentile { p: 0.95 };
                        }
                    });
                ui.end_row();
                match &mut state.spec.robust_objective {
                    RobustObjective::MeanKSigma { k } => {
                        ui.label("k");
                        ui.add(egui::DragValue::new(k).range(0.0..=4.0).speed(0.05));
                        ui.end_row();
                    }
                    RobustObjective::Percentile { p: q } => {
                        ui.label("percentile");
                        let mut v = *q * 100.0;
                        if ui
                            .add(egui::DragValue::new(&mut v).range(50.0..=99.5).suffix(" %"))
                            .changed()
                        {
                            *q = v / 100.0;
                        }
                        ui.end_row();
                    }
                    _ => {}
                }
            });
        ui.checkbox(
            &mut state.want_sobol,
            "Sobol indices (independent inputs only, slower)",
        );
    });
    ui.add_space(8.0);

    // Design point.
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, "Design point to test");
            help::tip(ui, "uncertainty.feasibility");
        });
        let k = ctx.units.show(Dim::WingLoading, 1.0);
        ui.horizontal(|ui| {
            if ui.radio(!state.custom_point, "Nominal optimum").clicked() {
                state.custom_point = false;
            }
            if ui.radio(state.custom_point, "Custom").clicked() {
                state.custom_point = true;
                if state.point_ws <= 0.0 {
                    if let Some(d) = &sol.design {
                        state.point_ws = d.ws * k.0;
                        state.point_loading = d.loading;
                    }
                }
            }
        });
        if state.custom_point {
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut state.point_ws)
                        .speed(0.3)
                        .suffix(format!(" {}", k.1)),
                );
                let (lk, label) = crate::tab_diagram::shown_loading(&sol.axis_label, ctx.units);
                let mut shown = state.point_loading * lk;
                let r = ui.add(
                    egui::DragValue::new(&mut shown)
                        .speed(0.002)
                        .fixed_decimals(3)
                        .prefix(format!("{label} ")),
                );
                if r.changed() {
                    state.point_loading = shown / lk;
                }
            });
            ui.label(
                RichText::new("Click the map to the right to move it.")
                    .small()
                    .weak(),
            );
        } else if let Some(d) = &sol.design {
            ui.label(
                RichText::new(format!(
                    "W/S {:.1} {}, {} {:.3}",
                    d.ws * k.0,
                    k.1,
                    crate::tab_diagram::shown_loading(&sol.axis_label, ctx.units).1,
                    d.loading * crate::tab_diagram::loading_factor(&sol.axis_label, ctx.units)
                ))
                .small()
                .weak(),
            );
        }
    });
    ui.add_space(8.0);

    // Inputs.
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, &format!("Uncertain inputs ({})", state.spec.inputs.len()));
            help::tip(ui, "uncertainty.inputs");
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Standard set")
                .on_hover_text("Typical conceptual-design spreads for every parameter this project has")
                .clicked()
            {
                state.spec.inputs = presets::default_inputs(ctx.project);
                state.spec.correlations.clear();
            }
            ui.menu_button("Add preset", |ui| {
                for pr in PRESETS {
                    let have = state.params.iter().any(|(n, _)| n == pr.path);
                    let used = state.spec.inputs.iter().any(|i| i.name == pr.path);
                    if ui
                        .add_enabled(have && !used, egui::Button::new(pr.label))
                        .on_hover_text(pr.help)
                        .clicked()
                    {
                        if let Some(i) = presets::preset_input(pr.id) {
                            state.spec.inputs.push(i);
                        }
                        ui.close();
                    }
                }
            });
            ui.menu_button("Add any parameter", |ui| {
                ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text("filter, e.g. cd0 or sfc"));
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    let f = state.filter.to_lowercase();
                    let mut shown = 0;
                    for (n, v) in &state.params {
                        if state.spec.inputs.iter().any(|i| &i.name == n) || !n.to_lowercase().contains(&f) {
                            continue;
                        }
                        shown += 1;
                        if shown > 120 {
                            ui.label("...refine the filter");
                            break;
                        }
                        if ui.button(format!("{n}  ({})", theme::fmt_num(*v))).clicked() {
                            let mut i = InputSpec::new(n, Family::Normal);
                            i.sd = Some(0.05);
                            if *v == 0.0 {
                                i.spread = Spread::Absolute;
                                i.sd = Some(0.01);
                            }
                            state.spec.inputs.push(i);
                            ui.close();
                        }
                    }
                });
            });
            if ui.button("Clear").clicked() {
                state.spec.inputs.clear();
                state.spec.correlations.clear();
            }
        });
        if state.spec.inputs.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("No uncertain inputs yet. Press Standard set for typical spreads, or add parameters one at a time.").weak());
        }
        let mut remove = None;
        for (idx, inp) in state.spec.inputs.iter_mut().enumerate() {
            ui.add_space(4.0);
            let nominal = state.params.iter().find(|(n, _)| n == &inp.name).map(|p| p.1);
            input_row(ui, idx, inp, nominal, &mut remove, p);
        }
        if let Some(i) = remove {
            let name = state.spec.inputs.remove(i).name;
            state.spec.correlations.retain(|c| c.a != name && c.b != name);
        }
    });
    ui.add_space(8.0);

    // Correlations.
    if state.spec.inputs.len() >= 2 {
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                theme::card_title(ui, "Correlations");
                help::tip(ui, "uncertainty.correlation");
            });
            let mut drop = None;
            for (i, c) in state.spec.correlations.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} / {}", short(&c.a), short(&c.b))).small());
                    ui.add(
                        egui::DragValue::new(&mut c.rho)
                            .range(-0.95..=0.95)
                            .speed(0.01)
                            .fixed_decimals(2),
                    );
                    if ui.small_button("x").clicked() {
                        drop = Some(i);
                    }
                });
            }
            if let Some(i) = drop {
                state.spec.correlations.remove(i);
            }
            let n = state.spec.inputs.len();
            state.corr_a = state.corr_a.min(n - 1);
            state.corr_b = state.corr_b.min(n - 1);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("corr-a")
                    .width(110.0)
                    .selected_text(short(&state.spec.inputs[state.corr_a].name))
                    .show_ui(ui, |ui| {
                        for (i, inp) in state.spec.inputs.iter().enumerate() {
                            ui.selectable_value(&mut state.corr_a, i, &inp.name);
                        }
                    });
                egui::ComboBox::from_id_salt("corr-b")
                    .width(110.0)
                    .selected_text(short(&state.spec.inputs[state.corr_b].name))
                    .show_ui(ui, |ui| {
                        for (i, inp) in state.spec.inputs.iter().enumerate() {
                            ui.selectable_value(&mut state.corr_b, i, &inp.name);
                        }
                    });
                ui.add(
                    egui::DragValue::new(&mut state.corr_rho)
                        .range(-0.95..=0.95)
                        .speed(0.01)
                        .fixed_decimals(2),
                );
                if ui.button("Add").clicked() && state.corr_a != state.corr_b {
                    let (a, b) = (
                        state.spec.inputs[state.corr_a].name.clone(),
                        state.spec.inputs[state.corr_b].name.clone(),
                    );
                    if !state
                        .spec
                        .correlations
                        .iter()
                        .any(|c| (c.a == a && c.b == b) || (c.a == b && c.b == a))
                    {
                        state.spec.correlations.push(acd_uncertainty::Correlation {
                            a,
                            b,
                            rho: state.corr_rho,
                        });
                        if let Err(e) = state.spec.validate() {
                            state.spec.correlations.pop();
                            state.error = Some(e.to_string());
                        }
                    }
                }
            });
        });
    }
}

/// Last two path components, for compact labels.
fn short(name: &str) -> String {
    let parts: Vec<&str> = name.split('.').collect();
    if parts.len() > 2 {
        parts[parts.len() - 2..].join(".")
    } else {
        name.to_string()
    }
}

fn input_row(
    ui: &mut egui::Ui,
    idx: usize,
    inp: &mut InputSpec,
    nominal: Option<f64>,
    remove: &mut Option<usize>,
    p: theme::Pal,
) {
    let rel = inp.spread == Spread::Relative;
    egui::Frame::NONE
        .fill(p.card_hover)
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let r = ui.label(RichText::new(short(&inp.name)).strong());
                r.on_hover_text(match nominal {
                    Some(v) => format!("{}\nnominal {}", inp.name, theme::fmt_num(v)),
                    None => format!("{}\nnot in this project: the run will report it", inp.name),
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("x").on_hover_text("Remove").clicked() {
                        *remove = Some(idx);
                    }
                    sparkline(ui, inp, nominal.unwrap_or(1.0), p);
                });
            });
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt(("fam", idx))
                    .width(86.0)
                    .selected_text(inp.dist.label())
                    .show_ui(ui, |ui| {
                        for f in Family::ALL {
                            let before = inp.dist;
                            ui.selectable_value(&mut inp.dist, f, f.label());
                            if before != inp.dist {
                                set_defaults(inp);
                            }
                        }
                    });
                egui::ComboBox::from_id_salt(("spr", idx))
                    .width(70.0)
                    .selected_text(if rel { "relative" } else { "absolute" })
                    .show_ui(ui, |ui| {
                        let before = inp.spread;
                        ui.selectable_value(&mut inp.spread, Spread::Relative, "relative");
                        ui.selectable_value(&mut inp.spread, Spread::Absolute, "absolute");
                        if before != inp.spread {
                            convert_spread(inp, nominal.unwrap_or(1.0));
                        }
                    });
                let scale = if inp.spread == Spread::Relative {
                    100.0
                } else {
                    1.0
                };
                let suffix = if inp.spread == Spread::Relative {
                    " %"
                } else {
                    ""
                };
                let drag = |ui: &mut egui::Ui, label: &str, v: &mut Option<f64>, def: f64| {
                    let mut x = v.unwrap_or(def) * scale;
                    let speed = if scale == 100.0 {
                        0.1
                    } else {
                        (def.abs().max(1e-3)) * 0.02
                    };
                    ui.label(RichText::new(label).small().weak());
                    if ui
                        .add(
                            egui::DragValue::new(&mut x)
                                .speed(speed)
                                .suffix(suffix)
                                .max_decimals(4),
                        )
                        .changed()
                    {
                        *v = Some(x / scale);
                    }
                };
                let base = nominal.unwrap_or(1.0).abs().max(1e-9);
                let def = if inp.spread == Spread::Relative {
                    0.05
                } else {
                    0.05 * base
                };
                match inp.dist {
                    Family::Normal | Family::Lognormal => {
                        drag(ui, "sd", &mut inp.sd, def);
                        if inp.dist == Family::Lognormal {
                            ui.label(RichText::new("mean = nominal").small().weak());
                        }
                    }
                    Family::Uniform => {
                        if inp.low.is_some() || inp.high.is_some() {
                            drag(ui, "low", &mut inp.low, -def);
                            drag(ui, "high", &mut inp.high, def);
                        } else {
                            drag(ui, "half width", &mut inp.half_width, def);
                        }
                    }
                    Family::Triangular => {
                        drag(ui, "low", &mut inp.low, -def);
                        drag(ui, "mode", &mut inp.mode, 0.0);
                        drag(ui, "high", &mut inp.high, def);
                    }
                }
            });
        });
}

fn set_defaults(inp: &mut InputSpec) {
    let rel = inp.spread == Spread::Relative;
    let s = inp
        .sd
        .or(inp.half_width)
        .or(inp.high)
        .unwrap_or(if rel { 0.05 } else { 0.0 })
        .abs();
    inp.sd = None;
    inp.half_width = None;
    inp.low = None;
    inp.high = None;
    inp.mode = None;
    match inp.dist {
        Family::Normal | Family::Lognormal => inp.sd = Some(s),
        Family::Uniform => inp.half_width = Some(s),
        Family::Triangular => {
            inp.low = Some(-s);
            inp.high = Some(s);
            inp.mode = Some(0.0);
        }
    }
}

/// Re-express the spread values when switching between relative and absolute.
fn convert_spread(inp: &mut InputSpec, nominal: f64) {
    let f = if inp.spread == Spread::Absolute {
        nominal.abs()
    } else {
        1.0 / nominal.abs().max(1e-12)
    };
    for v in [
        &mut inp.sd,
        &mut inp.half_width,
        &mut inp.low,
        &mut inp.high,
        &mut inp.mode,
        &mut inp.bias,
    ]
    .into_iter()
    .flatten()
    {
        *v *= f;
    }
}

/// Small density plot of the distribution as it will be sampled.
fn sparkline(ui: &mut egui::Ui, inp: &InputSpec, nominal: f64, p: theme::Pal) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(84.0, 22.0), egui::Sense::hover());
    let Ok(d) = inp.distribution(nominal) else {
        ui.painter().rect_stroke(
            rect,
            3.0,
            egui::Stroke::new(1.0_f32, p.bad),
            egui::StrokeKind::Inside,
        );
        return;
    };
    let (lo, hi) = (d.inv(0.001), d.inv(0.999));
    if hi.partial_cmp(&lo) != Some(std::cmp::Ordering::Greater) {
        return;
    }
    let n = 40;
    let xs: Vec<f64> = (0..=n)
        .map(|i| lo + (hi - lo) * i as f64 / n as f64)
        .collect();
    let dens: Vec<f64> = xs
        .windows(2)
        .map(|w| (d.cdf(w[1]) - d.cdf(w[0])) / (w[1] - w[0]))
        .collect();
    let m = dens.iter().cloned().fold(0.0, f64::max).max(1e-300);
    let pts: Vec<egui::Pos2> = dens
        .iter()
        .enumerate()
        .map(|(i, v)| {
            egui::pos2(
                rect.left() + rect.width() * (i as f32 + 0.5) / dens.len() as f32,
                rect.bottom() - 2.0 - (rect.height() - 4.0) * (*v / m) as f32,
            )
        })
        .collect();
    let pt = ui.painter();
    pt.add(egui::Shape::line(pts, egui::Stroke::new(1.5_f32, p.accent)));
    let nx = rect.left() + rect.width() * ((nominal - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
    pt.line_segment(
        [egui::pos2(nx, rect.top()), egui::pos2(nx, rect.bottom())],
        egui::Stroke::new(1.0_f32, p.dim.gamma_multiply(0.7)),
    );
}

// ---------------------------------------------------------------------------------------------
// Results.
// ---------------------------------------------------------------------------------------------

fn kpi(
    ui: &mut egui::Ui,
    title: &str,
    value: String,
    sub: String,
    color: Option<Color32>,
    tip: &str,
) {
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, title);
            help::tip(ui, tip);
        });
        let mut t = RichText::new(value).size(22.0).strong();
        if let Some(c) = color {
            t = t.color(c);
        }
        ui.label(t);
        ui.label(RichText::new(sub).small().weak());
    });
}

fn pct(x: f64) -> String {
    format!("{:.1} %", 100.0 * x)
}

fn results(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx, stale: bool) {
    let p = theme::pal(ui.ctx());
    let Some(study) = state.study.clone() else {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Uncertainty analysis").size(20.0).strong());
            ui.label("Choose which inputs are uncertain, then press Run study.");
            ui.label(RichText::new("You get the spread of the design mass, the chance that each constraint drives the design, the probability that a chosen (W/S, T/W) stays feasible, and the point that meets a reliability target.").weak());
        });
        return;
    };
    let u = ctx.units;
    let mk = u.show(Dim::Mass, 1.0);
    if stale {
        ui.colored_label(
            p.warn,
            "Inputs changed since this run. Press Run study to refresh.",
        );
    }

    // KPI row.
    let f = &study.fixed;
    let pf_col = if f.p_feasible >= study.reliability {
        p.good
    } else if f.p_feasible >= 0.5 {
        p.warn
    } else {
        p.bad
    };
    cols(ui, 4, 150.0, |c| {
        kpi(
            &mut c[0],
            "Takeoff mass",
            format!("{:.0} {}", study.mass.mean * mk.0, mk.1),
            format!(
                "sd {:.0}, 5-95 %: {:.0} to {:.0}",
                study.mass.sd * mk.0,
                study.mass.p05 * mk.0,
                study.mass.p95 * mk.0
            ),
            None,
            "uncertainty.mass",
        );
        kpi(
            &mut c[1 % c.len()],
            "Feasible at design point",
            pct(f.p_feasible),
            format!("95 % interval {} to {}", pct(f.ci95.0), pct(f.ci95.1)),
            Some(pf_col),
            "uncertainty.feasibility",
        );
        let (dn, dp) = study.drivers.first().cloned().unwrap_or(("-".into(), 0.0));
        kpi(
            &mut c[2 % c.len()],
            "Most likely driver",
            pct(dp),
            dn,
            None,
            "uncertainty.drivers",
        );
        kpi(
            &mut c[3 % c.len()],
            "Nominal optimum",
            format!("{:.0} {}", study.nominal.w0 * mk.0, mk.1),
            format!(
                "mean is {:+.1} % from nominal",
                100.0 * (study.mass.mean - study.nominal.w0) / study.nominal.w0
            ),
            None,
            "uncertainty.mass",
        );
    });
    ui.add_space(8.0);

    if let Some(r) = state.robust.clone() {
        robust_card(state, ui, ctx, &r);
        ui.add_space(8.0);
    }

    // Map.
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, "Probability of feasibility over the design space");
            help::tip(ui, "uncertainty.map");
        });
        ui.label(RichText::new("Colour is the chance that a design at that (W/S, loading) meets every constraint. Click to test a point. The white line is the reliability target; dashed is the nominal envelope.").small().weak());
        heat_plot(state, ui, ctx, &study);
    });
    ui.add_space(8.0);

    // Histogram.
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, "Distribution");
            egui::ComboBox::from_id_salt("unc-metric")
                .selected_text(METRICS[state.metric])
                .show_ui(ui, |ui| {
                    for (i, m) in METRICS.iter().enumerate() {
                        ui.selectable_value(&mut state.metric, i, *m);
                    }
                });
            help::tip(ui, "uncertainty.mass");
        });
        histogram(ui, &study, state.metric, u);
    });
    ui.add_space(8.0);

    cols(ui, 2, 260.0, |cols| {
        theme::card_frame(cols[0].ctx()).show(&mut cols[0], |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                theme::card_title(ui, "What drives the mass");
                help::tip(ui, "uncertainty.sensitivity");
            });
            tornado(ui, &study, u);
        });
        theme::card_frame(cols[1].ctx()).show(&mut cols[1], |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                theme::card_title(ui, "Which constraint drives the design");
                help::tip(ui, "uncertainty.drivers");
            });
            driver_bars(ui, &study);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                theme::card_title(ui, "Violated at the design point");
            });
            let mut v: Vec<_> = f.violation.iter().filter(|x| x.1 > 0.0).collect();
            v.sort_by(|a, b| b.1.total_cmp(&a.1));
            if v.is_empty() {
                ui.label(RichText::new("No constraint is violated in any sample.").weak());
            }
            for (n, pr) in v.iter().take(6) {
                prob_bar(ui, n, *pr, p.bad);
            }
        });
    });
    ui.add_space(8.0);

    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, "Convergence");
            help::tip(ui, "uncertainty.convergence");
        });
        convergence(ui, &study, u);
    });

    if let Some(so) = &study.sobol {
        ui.add_space(8.0);
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::card_title(ui, "Sobol indices (first order | total)");
            for s in so {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(short(&s.name)).small());
                    ui.label(
                        RichText::new(format!("{:.2} | {:.2}", s.first, s.total))
                            .small()
                            .strong(),
                    );
                });
            }
        });
    }
    for n in &study.notes {
        ui.label(RichText::new(n).small().weak());
    }
}

/// `n` equal columns that never go negative in a narrow pane (unlike `Ui::columns`) and, unlike
/// `horizontal_wrapped`, size framed cards correctly.
fn cols(ui: &mut egui::Ui, n: usize, min_w: f32, add: impl FnOnce(&mut [egui::Ui])) {
    let gap = 10.0;
    let n = if ui.available_width() < (min_w + gap) * n as f32 {
        ((ui.available_width() / (min_w + gap)) as usize).max(1)
    } else {
        n
    };
    let w = ((ui.available_width() - gap * (n as f32 - 1.0)) / n as f32).max(100.0);
    let top = ui.cursor().min;
    let mut uis: Vec<egui::Ui> = (0..n)
        .map(|i| {
            let x = top.x + i as f32 * (w + gap);
            let rect = egui::Rect::from_min_size(egui::pos2(x, top.y), egui::vec2(w, 4000.0));
            ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            )
        })
        .collect();
    add(&mut uis);
    let h = uis
        .iter()
        .map(|u| u.min_rect().height())
        .fold(0.0, f32::max);
    ui.advance_cursor_after_rect(egui::Rect::from_min_size(
        top,
        egui::vec2(n as f32 * w + gap * (n as f32 - 1.0), h),
    ));
}

fn prob_bar(ui: &mut egui::Ui, name: &str, p: f64, color: Color32) {
    ui.horizontal(|ui| {
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 18.0), egui::Sense::hover());
        let pt = ui.painter_at(rect);
        let th = theme::pal(ui.ctx());
        pt.rect_filled(rect, 4.0, th.card_hover);
        let mut r = rect;
        r.set_width((rect.width() * p as f32).max(2.0));
        pt.rect_filled(r, 4.0, color.gamma_multiply(0.85));
        pt.text(
            rect.left_center() + egui::vec2(6.0, 0.0),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(12.0),
            th.text,
        );
        pt.text(
            rect.right_center() - egui::vec2(6.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            pct(p),
            egui::FontId::proportional(12.0),
            th.text,
        );
        resp.on_hover_text(name);
    });
}

fn driver_bars(ui: &mut egui::Ui, s: &StudyResult) {
    let p = theme::pal(ui.ctx());
    for (i, (n, pr)) in s.drivers.iter().take(7).enumerate() {
        prob_bar(
            ui,
            n,
            *pr,
            if i == 0 {
                p.accent
            } else {
                theme::series_color(i)
            },
        );
    }
}

fn robust_card(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx, r: &RobustResult) {
    let p = theme::pal(ui.ctx());
    let u = ctx.units;
    let (mk, wk) = (u.show(Dim::Mass, 1.0), u.show(Dim::WingLoading, 1.0));
    let stale = state.robust_sig != run_sig(project_sig(ctx.project), &state.spec, None, false);
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, &format!("Robust design for {} reliability", pct(r.reliability)));
            help::tip(ui, "uncertainty.robust");
            if stale {
                ui.colored_label(p.warn, "out of date");
            }
        });
        ui.label(
            RichText::new(format!(
                "W/S {:.1} {}, {} {:.3}",
                r.ws * wk.0,
                wk.1,
                ctx.solution.map_or("loading", |s| {
                    crate::tab_diagram::shown_loading(&s.axis_label, ctx.units).1
                }),
                r.loading
                    * ctx.solution.map_or(1.0, |s| {
                        crate::tab_diagram::loading_factor(&s.axis_label, ctx.units)
                    })
            ))
            .size(18.0)
            .strong(),
        );
        ui.label(format!(
            "{}: {:.0} {} ({:+.1} % against the nominal optimum of {:.0} {}).",
            r.objective,
            r.objective_value * mk.0,
            mk.1,
            r.mass_penalty_pct,
            r.nominal.w0 * mk.0,
            mk.1
        ));
        ui.label(format!(
            "Feasible in {} of an independent validation set (95 % interval {} to {}); the nominal optimum is feasible in {}.",
            pct(r.p_validation),
            pct(r.p_validation_ci.0),
            pct(r.p_validation_ci.1),
            pct(r.nominal_p_feasible)
        ));
        ui.horizontal(|ui| {
            if ui.button("Test this point").on_hover_text("Run the study with the design point set here").clicked() {
                state.custom_point = true;
                state.point_ws = r.ws * wk.0;
                state.point_loading = r.loading;
                let pt = Some((r.ws, r.loading));
                run_clicked(state, ctx, pt);
            }
        });
    });
}

fn heat_plot(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx, s: &Arc<StudyResult>) {
    let p = theme::pal(ui.ctx());
    let k = ctx.units.show(Dim::WingLoading, 1.0);
    let h = &s.heatmap;
    // Loadings are stored in SI and drawn in the project's units.
    let lk = crate::tab_diagram::loading_factor(&s.axis_label, ctx.units);
    let key = Arc::as_ptr(s) as u64;
    if state.heat.as_ref().map(|x| x.0) != Some(key) {
        let tex = ui
            .ctx()
            .load_texture("unc-heat", heat_image(h), egui::TextureOptions::LINEAR);
        state.heat = Some((key, tex));
    }
    let tex = state.heat.as_ref().unwrap().1.clone();
    let g = h.ws.len();
    let dx = (h.ws[g - 1] - h.ws[0]) / (g - 1) as f64;
    let dl = h.loading[1] - h.loading[0];
    let (x0, x1) = ((h.ws[0] - dx / 2.0) * k.0, (h.ws[g - 1] + dx / 2.0) * k.0);
    let (y0, y1) = (
        (h.loading[0] - dl / 2.0) * lk,
        (h.loading[h.loading.len() - 1] + dl / 2.0) * lk,
    );
    let env: &Envelope = &s.envelope;
    // Smallest loading reaching the target reliability at each W/S.
    let rel_line: Vec<[f64; 2]> = (0..g)
        .filter_map(|j| {
            (0..h.loading.len())
                .find(|&i| h.p[i * g + j] >= s.reliability)
                .map(|i| [h.ws[j] * k.0, h.loading[i] * lk])
        })
        .collect();
    let mut hover = None;
    let mut clicked_at = None;
    theme::plot_scope(ui, |ui| {
        let r = crate::theme::gplot("unc-heat")
            .height(360.0)
            .x_axis_label(format!("W/S ({})", k.1))
            .y_axis_label(crate::tab_diagram::shown_loading(&s.axis_label, ctx.units).1)
            .allow_scroll(false)
            .allow_zoom(false)
            .allow_drag(false)
            .allow_boxed_zoom(false)
            .label_formatter(|_, _| String::new())
            .include_x(x0)
            .include_x(x1)
            .include_y(y0)
            .include_y(y1)
            .show(ui, |pu| {
                pu.image(PlotImage::new(
                    "P(feasible)",
                    tex.id(),
                    PlotPoint::new(0.5 * (x0 + x1), 0.5 * (y0 + y1)),
                    egui::vec2((x1 - x0) as f32, (y1 - y0) as f32),
                ));
                if !rel_line.is_empty() {
                    pu.line(
                        Line::new(
                            format!("{} target", pct(s.reliability)),
                            PlotPoints::from(rel_line.clone()),
                        )
                        .color(Color32::WHITE)
                        .width(2.6_f32),
                    );
                }
                let nom: Vec<[f64; 2]> = env
                    .ws
                    .iter()
                    .zip(&env.nominal)
                    .filter_map(|(w, v)| v.map(|v| [w * k.0, v * lk]))
                    .collect();
                pu.line(
                    Line::new("nominal envelope", PlotPoints::from(nom))
                        .color(p.text)
                        .width(1.6_f32)
                        .style(LineStyle::dashed_dense()),
                );
                pu.points(
                    Points::new(
                        "nominal optimum",
                        vec![[s.nominal.ws * k.0, s.nominal.loading * lk]],
                    )
                    .radius(6.0_f32)
                    .color(p.warn),
                );
                pu.points(
                    Points::new(
                        "tested design",
                        vec![[s.fixed.ws * k.0, s.fixed.loading * lk]],
                    )
                    .shape(egui_plot::MarkerShape::Diamond)
                    .radius(8.0_f32)
                    .color(Color32::WHITE),
                );
                if let Some(rb) = &state.robust {
                    pu.points(
                        Points::new("robust point", vec![[rb.ws * k.0, rb.loading * lk]])
                            .shape(egui_plot::MarkerShape::Asterisk)
                            .radius(9.0_f32)
                            .color(Color32::from_rgb(90, 220, 255)),
                    );
                }
                hover = pu.pointer_coordinate();
            });
        if r.response.clicked() {
            if let Some(pos) = r.response.interact_pointer_pos() {
                let v = r.transform.value_from_position(pos);
                clicked_at = Some((v.x, v.y));
            }
        }
        if let Some(hp) = hover {
            let j = nearest(&h.ws.iter().map(|w| w * k.0).collect::<Vec<_>>(), hp.x);
            let i = nearest(&h.loading, hp.y / lk);
            if r.response.hovered() {
                r.response.on_hover_text(format!(
                    "W/S {:.1} {}, loading {:.3}: feasible in {}",
                    hp.x,
                    k.1,
                    hp.y,
                    pct(h.p[i * g + j])
                ));
            }
        }
    });
    if let Some((x, y)) = clicked_at {
        if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
            state.custom_point = true;
            state.point_ws = x;
            state.point_loading = y / lk;
            run_clicked(state, ctx, Some((x / k.0, y / lk)));
        }
    }
}

fn histogram(ui: &mut egui::Ui, s: &StudyResult, metric: usize, u: UnitSystem) {
    let p = theme::pal(ui.ctx());
    let Some(raw) = &s.raw else {
        ui.label("Raw samples were not kept for this run.");
        return;
    };
    let (data, summary, nominal, unit, factor): (
        Vec<f64>,
        &acd_uncertainty::stats::Summary,
        Option<f64>,
        &str,
        f64,
    ) = match metric {
        0 => (
            raw.w0.clone(),
            &s.mass,
            Some(s.nominal.w0),
            u.show(Dim::Mass, 1.0).1,
            u.show(Dim::Mass, 1.0).0,
        ),
        1 => (
            raw.fixed_w0
                .iter()
                .copied()
                .filter(|x| x.is_finite())
                .collect(),
            &s.fixed.mass,
            Some(s.nominal.w0),
            u.show(Dim::Mass, 1.0).1,
            u.show(Dim::Mass, 1.0).0,
        ),
        2 => (
            raw.fuel.clone(),
            &s.fuel,
            Some(s.nominal.fuel),
            u.show(Dim::Mass, 1.0).1,
            u.show(Dim::Mass, 1.0).0,
        ),
        3 => (
            raw.loading.clone(),
            &s.loading,
            Some(s.nominal.loading),
            "",
            1.0,
        ),
        _ => (
            raw.ws.clone(),
            &s.ws,
            Some(s.nominal.ws),
            u.show(Dim::WingLoading, 1.0).1,
            u.show(Dim::WingLoading, 1.0).0,
        ),
    };
    if data.len() < 5 {
        ui.label("Not enough samples.");
        return;
    }
    let (lo, hi) = (summary.min * factor, summary.max * factor);
    let bins = ((data.len() as f64).sqrt() as usize).clamp(12, 50);
    let w = ((hi - lo) / bins as f64).max(1e-12);
    let mut counts = vec![0usize; bins];
    for v in &data {
        let b = (((v * factor) - lo) / w) as usize;
        counts[b.min(bins - 1)] += 1;
    }
    let n = data.len() as f64;
    let bars: Vec<Bar> = counts
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let x = lo + (i as f64 + 0.5) * w;
            let inside = x >= summary.p05 * factor && x <= summary.p95 * factor;
            Bar::new(x, *c as f64 / n * 100.0)
                .width(w * 0.96)
                .fill(if inside {
                    p.accent.gamma_multiply(0.85)
                } else {
                    p.accent.gamma_multiply(0.4)
                })
        })
        .collect();
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot(("unc-hist", metric))
            .height(210.0)
            .x_axis_label(format!("{} ({unit})", METRICS[metric]).replace(" ()", ""))
            .y_axis_label("share of samples (%)")
            .allow_scroll(false)
            .allow_zoom(false)
            .allow_boxed_zoom(false)
            .include_y(0.0)
            .show(ui, |pu| {
                pu.bar_chart(BarChart::new("samples", bars));
                pu.vline(
                    VLine::new(
                        format!("mean {}", theme::fmt_num(summary.mean * factor)),
                        summary.mean * factor,
                    )
                    .color(p.good)
                    .width(2.0_f32),
                );
                if let Some(nv) = nominal {
                    pu.vline(
                        VLine::new(
                            format!("nominal {}", theme::fmt_num(nv * factor)),
                            nv * factor,
                        )
                        .color(p.warn)
                        .style(LineStyle::dashed_dense()),
                    );
                }
            });
    });
    ui.label(
        RichText::new(format!(
            "mean {}, sd {}, 5 % {}, 50 % {}, 95 % {} {unit}  (shaded: 5 to 95 %)",
            theme::fmt_num(summary.mean * factor),
            theme::fmt_num(summary.sd * factor),
            theme::fmt_num(summary.p05 * factor),
            theme::fmt_num(summary.p50 * factor),
            theme::fmt_num(summary.p95 * factor)
        ))
        .small()
        .weak(),
    );
}

fn tornado(ui: &mut egui::Ui, s: &StudyResult, u: UnitSystem) {
    let p = theme::pal(ui.ctx());
    let mk = u.show(Dim::Mass, 1.0);
    let mut rows: Vec<_> = s.sensitivity.iter().collect();
    rows.sort_by(|a, b| {
        (b.mass_high - b.mass_low)
            .abs()
            .total_cmp(&(a.mass_high - a.mass_low).abs())
    });
    rows.truncate(10);
    let names: Vec<String> = rows.iter().map(|r| short(&r.name)).collect();
    let mean = s.mass.mean * mk.0;
    let n = rows.len();
    let bars: Vec<Bar> = rows
        .iter()
        .enumerate()
        .flat_map(|(i, r)| {
            let y = (n - 1 - i) as f64;
            let (lo, hi) = (r.mass_low * mk.0, r.mass_high * mk.0);
            // Colour by what the high end of the input does: more mass (red) or less (blue).
            let (a, b) = (lo.min(hi), lo.max(hi));
            let c = if r.spearman_mass >= 0.0 {
                p.bad
            } else {
                p.accent
            };
            vec![
                Bar::new(y, (mean - a).max(0.0))
                    .base_offset(a)
                    .width(0.62)
                    .fill(c.gamma_multiply(0.55 + 0.35 * r.s1_mass.sqrt() as f32)),
                Bar::new(y, (b - mean).max(0.0))
                    .base_offset(mean)
                    .width(0.62)
                    .fill(c),
            ]
        })
        .collect();
    let names2 = names.clone();
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("unc-tornado")
            .height(26.0 * n as f32 + 50.0)
            .x_axis_label(format!("takeoff mass ({})", mk.1))
            .allow_scroll(false)
            .allow_zoom(false)
            .allow_boxed_zoom(false)
            .allow_drag(false)
            .y_axis_formatter(move |m, _| {
                let i = m.value.round();
                if (m.value - i).abs() < 0.05 && i >= 0.0 && (i as usize) < names2.len() {
                    names2[names2.len() - 1 - i as usize].clone()
                } else {
                    String::new()
                }
            })
            .show(ui, |pu| {
                pu.bar_chart(BarChart::new("contribution", bars).horizontal());
                pu.vline(VLine::new("mean", mean).color(p.dim));
            });
    });
    ui.label(RichText::new("Bars: mean mass when the input is in its lowest and highest 10 %. Red: more input, more mass.").small().weak());
    egui::Grid::new("unc-sens")
        .num_columns(3)
        .spacing([14.0, 2.0])
        .show(ui, |ui| {
            ui.label(RichText::new("input").small().weak());
            ui.label(RichText::new("rank corr.").small().weak());
            ui.label(RichText::new("variance share").small().weak());
            ui.end_row();
            let mut by_s1: Vec<_> = s.sensitivity.iter().collect();
            by_s1.sort_by(|a, b| b.s1_mass.total_cmp(&a.s1_mass));
            for r in by_s1.iter().take(8) {
                ui.label(RichText::new(short(&r.name)).small());
                ui.label(RichText::new(format!("{:+.2}", r.spearman_mass)).small());
                ui.label(RichText::new(pct(r.s1_mass)).small());
                ui.end_row();
            }
        });
}

fn convergence(ui: &mut egui::Ui, s: &StudyResult, u: UnitSystem) {
    let p = theme::pal(ui.ctx());
    let mk = u.show(Dim::Mass, 1.0);
    if s.convergence.len() < 2 {
        ui.label("Too few samples to show convergence.");
        return;
    }
    let mean: Vec<[f64; 2]> = s
        .convergence
        .iter()
        .map(|c| [c.n as f64, c.mean_mass * mk.0])
        .collect();
    let band: Vec<[f64; 2]> = s
        .convergence
        .iter()
        .map(|c| [c.n as f64, c.ci_high * mk.0])
        .chain(
            s.convergence
                .iter()
                .rev()
                .map(|c| [c.n as f64, c.ci_low * mk.0]),
        )
        .collect();
    let pf: Vec<[f64; 2]> = s
        .convergence
        .iter()
        .map(|c| [c.n as f64, c.p_feasible * 100.0])
        .collect();
    let pband: Vec<[f64; 2]> = s
        .convergence
        .iter()
        .map(|c| [c.n as f64, c.p_ci_high * 100.0])
        .chain(
            s.convergence
                .iter()
                .rev()
                .map(|c| [c.n as f64, c.p_ci_low * 100.0]),
        )
        .collect();
    cols(ui, 2, 260.0, |cols| {
        theme::plot_scope(&mut cols[0], |ui| {
            crate::theme::gplot("unc-conv-mass")
                .height(150.0)
                .x_axis_label("samples")
                .y_axis_label(format!("mean mass ({})", mk.1))
                .allow_scroll(false)
                .allow_zoom(false)
                .allow_boxed_zoom(false)
                .show(ui, |pu| {
                    crate::theme::concave_polygon(
                        pu,
                        "95 % interval",
                        band,
                        p.accent.gamma_multiply(0.25),
                        egui::Stroke::NONE,
                    );
                    pu.line(
                        Line::new("running mean", PlotPoints::from(mean))
                            .color(p.accent)
                            .width(2.0_f32),
                    );
                });
        });
        theme::plot_scope(&mut cols[1], |ui| {
            crate::theme::gplot("unc-conv-pf")
                .height(150.0)
                .x_axis_label("samples")
                .y_axis_label("feasible (%)")
                .allow_scroll(false)
                .allow_zoom(false)
                .allow_boxed_zoom(false)
                .show(ui, |pu| {
                    crate::theme::concave_polygon(
                        pu,
                        "95 % interval",
                        pband,
                        p.good.gamma_multiply(0.25),
                        egui::Stroke::NONE,
                    );
                    pu.line(
                        Line::new("running probability", PlotPoints::from(pf))
                            .color(p.good)
                            .width(2.0_f32),
                    );
                });
        });
    });
    let last = s.convergence.last().unwrap();
    ui.label(
        RichText::new(format!(
            "At {} samples the mean mass is known to +/- {:.0} {} and the feasibility probability to {} to {}.",
            last.n,
            0.5 * (last.ci_high - last.ci_low) * mk.0,
            mk.1,
            pct(last.p_ci_low),
            pct(last.p_ci_high)
        ))
        .small()
        .weak(),
    );
}

/// Draw the 5 to 95 % band and median of the required loading of `study` into a plot whose x axis is
/// W/S times `k`. Used by the Diagram tab overlay.
pub fn draw_band(pu: &mut egui_plot::PlotUi, study: &StudyResult, k: f64, ky: f64, color: Color32) {
    let e = &study.envelope;
    // Only where the 95 % end exists (at least 95 % of the samples have a boundary there), so the
    // polygon closes cleanly.
    let both = |a: &[Option<f64>], j: usize| e.p95[j].is_some().then_some(a[j]).flatten();
    let ser = |a: &[Option<f64>]| -> Vec<[f64; 2]> {
        (0..e.ws.len())
            .filter_map(|j| both(a, j).map(|v| [e.ws[j] * k, v * ky]))
            .collect()
    };
    let (upper, lower, med) = (ser(&e.p95), ser(&e.p05), ser(&e.p50));
    if upper.len() > 1 && lower.len() > 1 {
        let poly: Vec<[f64; 2]> = upper.iter().chain(lower.iter().rev()).copied().collect();
        crate::theme::concave_polygon(
            pu,
            "5 to 95 % envelope",
            poly,
            color.gamma_multiply(0.22),
            egui::Stroke::NONE,
        );
    }
    if med.len() > 1 {
        pu.line(
            Line::new("median envelope", PlotPoints::from(med))
                .color(color)
                .width(1.4_f32)
                .style(LineStyle::dashed_loose()),
        );
    }
}
