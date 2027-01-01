//! Trade-study tab: Pareto front and weighted-sum sweep over the feasible design space,
//! computed on a background thread so the UI never blocks.

use crate::Ctx;
use acd_core::design_space::DesignSpace;
use acd_core::pareto::{self, FrontPoint, Metric, ParetoResult, WeightedPoint};
use acd_core::units::{Dim, UnitSystem};
use acd_core::{Project, Solution};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Legend, Line, MarkerShape, PlotPoints, Points};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use web_time::Instant;

static LAST: Mutex<Option<Arc<ParetoResult>>> = Mutex::new(None);

/// The most recently computed Pareto result (shared with the Reports tab).
pub fn last_result() -> Option<Arc<ParetoResult>> {
    LAST.lock().ok().and_then(|g| g.clone())
}

const OBJ_COLORS: [Color32; 3] = [
    Color32::from_rgb(225, 87, 89),
    Color32::from_rgb(89, 161, 79),
    Color32::from_rgb(242, 142, 43),
];
const FRONT_COLOR: Color32 = Color32::from_rgb(78, 121, 167);

/// Everything one finished background run produces.
struct Computed {
    result: Arc<ParetoResult>,
    sweep: Vec<WeightedPoint>,
    propeller: bool,
    /// Design-space summary of the same candidates (no extra solve).
    space: Option<DesignSpace>,
    /// Front index of the best point per objective.
    optima: Vec<usize>,
    elapsed: Duration,
    sig: u64,
}

struct Msg {
    generation: u64,
    computed: Computed,
}

pub struct State {
    objectives: Vec<Metric>,
    weights: [f64; 3],
    divisions: usize,
    live: bool,
    generation: u64,
    latest: Arc<AtomicU64>,
    running: bool,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    computed: Option<Computed>,
    selected: Option<usize>,
    /// For three objectives: plotted pair (x, y); the remaining one colours the points.
    pair: (usize, usize),
    /// 0 Pareto front, 1 Design space, 2 Decisions.
    view: usize,
    /// File position (1-based) of the decision shown in the detail pane.
    decision: Option<usize>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        State {
            objectives: vec![Metric::TakeoffWeight, Metric::InstalledPower],
            weights: [1.0; 3],
            divisions: 10,
            live: false,
            generation: 0,
            latest: Arc::new(AtomicU64::new(0)),
            running: false,
            tx,
            rx,
            computed: None,
            selected: None,
            pair: (0, 1),
            // ACD_UI_TRADE_VIEW=0|1|2 opens a sub-view (docs screenshots).
            view: std::env::var("ACD_UI_TRADE_VIEW")
                .ok()
                .and_then(|v| v.parse().ok())
                .filter(|v| *v < 3)
                .unwrap_or(0),
            decision: None,
        }
    }
}

/// Hash of everything that influences the computation.
fn signature(p: &Project, objs: &[Metric], weights: &[f64], divisions: usize) -> u64 {
    let mut h = DefaultHasher::new();
    crate::sig::project_hash(p).hash(&mut h);
    for o in objs {
        o.label().hash(&mut h);
    }
    for w in weights {
        w.to_bits().hash(&mut h);
    }
    divisions.hash(&mut h);
    h.finish()
}

/// Index of the point nearest to `target`, with each axis normalised by `scale`.
pub fn nearest_point(points: &[[f64; 2]], target: [f64; 2], scale: [f64; 2]) -> Option<usize> {
    let sx = if scale[0] > 0.0 { scale[0] } else { 1.0 };
    let sy = if scale[1] > 0.0 { scale[1] } else { 1.0 };
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            (
                i,
                ((p[0] - target[0]) / sx).powi(2) + ((p[1] - target[1]) / sy).powi(2),
            )
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Index in `front` of the point with the smallest value of objective `j`.
fn best_for(front: &[FrontPoint], j: usize) -> usize {
    front
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.values[j].total_cmp(&b.1.values[j]))
        .map_or(0, |(i, _)| i)
}

/// Toggle `m` in the ordered objective list, keeping at most three and at least two.
fn toggle(objs: &mut Vec<Metric>, m: Metric) {
    if let Some(i) = objs.iter().position(|x| *x == m) {
        if objs.len() > 2 {
            objs.remove(i);
        }
    } else if objs.len() < 3 {
        objs.push(m);
    }
}

/// Blue to yellow ramp for t in [0, 1].
fn ramp(t: f64) -> Color32 {
    let t = t.clamp(0.0, 1.0) as f32;
    let (a, b, c) = (
        [68.0, 1.0, 84.0],
        [33.0, 145.0, 140.0],
        [253.0, 231.0, 37.0],
    );
    let (p, q, u) = if t < 0.5 {
        (a, b, t * 2.0)
    } else {
        (b, c, (t - 0.5) * 2.0)
    };
    let f = |i: usize| (p[i] + (q[i] - p[i]) * u) as u8;
    Color32::from_rgb(f(0), f(1), f(2))
}

fn spawn_run(state: &mut State, ctx: &Ctx, sol: &Solution) {
    state.generation += 1;
    let generation = state.generation;
    state.latest.store(generation, Ordering::SeqCst);
    state.running = true;
    let (project, sol) = (ctx.project.clone(), sol.clone());
    let objs = state.objectives.clone();
    let weights: Vec<f64> = state.weights[..objs.len()].to_vec();
    let divisions = state.divisions;
    let sig = signature(&project, &objs, &weights, divisions);
    let (tx, latest, egui) = (state.tx.clone(), state.latest.clone(), ctx.egui.clone());
    crate::plat::spawn("pareto", move || {
        let t0 = Instant::now();
        let superseded = || latest.load(Ordering::SeqCst) != generation;
        let cands = pareto::candidates(&project, &sol);
        if superseded() {
            return;
        }
        let space =
            acd_core::design_space::summarize(&sol, &cands, project.propulsion.is_propeller());
        let sweep = pareto::sweep_of(&cands, &objs, divisions);
        if superseded() {
            return;
        }
        let result = pareto::front_of(cands, &objs, Some(&weights));
        let optima = (0..objs.len())
            .map(|j| best_for(&result.front, j))
            .collect();
        let computed = Computed {
            result: Arc::new(result),
            sweep,
            propeller: project.propulsion.is_propeller(),
            space,
            optima,
            elapsed: t0.elapsed(),
            sig,
        };
        let _ = tx.send(Msg {
            generation,
            computed,
        });
        egui.request_repaint();
    });
}

fn poll(state: &mut State) {
    while let Ok(m) = state.rx.try_recv() {
        if m.generation == state.generation {
            if let Ok(mut g) = LAST.lock() {
                *g = Some(m.computed.result.clone());
            }
            state.running = false;
            state.selected = None;
            state.computed = Some(m.computed);
        }
    }
}

pub fn show(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    poll(state);
    let Some(sol) = ctx.solution else {
        ui.label("Waiting for the first solve.");
        return;
    };
    ui.horizontal_wrapped(|ui| {
        crate::controls::segmented(
            ui,
            &mut state.view,
            &["Pareto front", "Design space", "Decisions"],
        );
        crate::help::tip(
            ui,
            if state.view == 2 {
                "buildup.decisions"
            } else {
                "pareto.trade_study"
            },
        );
    });
    ui.add_space(4.0);
    if state.view == 2 {
        decisions_view(state, ui, sol);
        return;
    }
    let propeller = ctx.project.propulsion.is_propeller();
    let weights: Vec<f64> = state.weights[..state.objectives.len()].to_vec();
    let sig = signature(ctx.project, &state.objectives, &weights, state.divisions);
    let stale = state.computed.as_ref().is_none_or(|c| c.sig != sig);
    let mut run = false;

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Objectives (2 or 3, all minimised):").strong());
        for m in Metric::ALL {
            let mut on = state.objectives.contains(&m);
            let name = if m == Metric::InstalledPower && !propeller {
                "installed thrust"
            } else if m == Metric::InstalledPower {
                "installed power"
            } else {
                m.label()
            };
            if ui.checkbox(&mut on, name).changed() {
                toggle(&mut state.objectives, m);
                state.pair = (0, 1);
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        // A slider with a text label is its own nested row and never wraps, so size the tracks to fit.
        let n = state.objectives.len().max(1) as f32;
        ui.spacing_mut().slider_width = (ui.available_width() / n - 230.0).clamp(40.0, 100.0);
        for (j, m) in state.objectives.clone().iter().enumerate() {
            ui.add(
                egui::Slider::new(&mut state.weights[j], 0.0..=1.0)
                    .fixed_decimals(2)
                    .text(format!("w {}", m.label())),
            );
        }
    });
    ui.horizontal_wrapped(|ui| {
        run |= ui
            .add_enabled(
                !state.running || stale,
                egui::Button::new("Run trade study"),
            )
            .clicked();
        ui.add(egui::Slider::new(&mut state.divisions, 2..=30).text("sweep divisions"));
        ui.checkbox(&mut state.live, "live")
            .on_hover_text("Recompute automatically when the project changes");
        if state.running {
            ui.spinner();
            ui.label("computing…");
        } else if let Some(c) = &state.computed {
            let tag = if stale { "  (out of date)" } else { "" };
            ui.label(format!(
                "{} candidates, {} front points, {} sweep picks, {:.0} ms{tag}",
                c.result.candidates_evaluated,
                c.result.front.len(),
                c.sweep.len(),
                c.elapsed.as_secs_f64() * 1e3
            ));
        }
    });
    if run || state.generation == 0 || (state.live && stale && !state.running) {
        spawn_run(state, ctx, sol);
    }
    ui.separator();

    let Some(c) = &state.computed else {
        if !state.running {
            ui.label("Pick objectives and press Run trade study.");
        }
        return;
    };
    if c.result.front.is_empty() {
        ui.colored_label(
            Color32::from_rgb(230, 170, 60),
            "No feasible designs, so there is no front. Relax a constraint or widen the sweep.",
        );
        return;
    }
    let u = ctx.units;
    if state.view == 1 {
        design_space_view(ui, c.space.as_ref(), u);
        return;
    }
    let k = c.result.objectives.len();
    if k == 3 {
        ui.horizontal_wrapped(|ui| {
            let names: Vec<String> = c
                .result
                .objectives
                .iter()
                .map(|m| m.label().to_string())
                .collect();
            let (mut x, mut y) = state.pair;
            egui::ComboBox::from_label("x axis")
                .selected_text(&names[x])
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut x, i, n);
                    }
                });
            egui::ComboBox::from_label("y axis")
                .selected_text(&names[y])
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut y, i, n);
                    }
                });
            if x == y {
                y = (0..3).find(|i| *i != x).unwrap_or(0);
            }
            state.pair = (x, y);
            let z = 3 - x - y;
            let (lo, hi) = c
                .result
                .front
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), f| {
                    (l.min(f.values[z]), h.max(f.values[z]))
                });
            let (lo, unit) = c.result.objectives[z].display(ctx.units, c.propeller, lo);
            let hi = c.result.objectives[z].display(ctx.units, c.propeller, hi).0;
            ui.label(format!("colour: {}", names[z]));
            ui.label(format!("{lo:.1}"));
            let (r, _) = ui.allocate_exact_size(egui::vec2(120.0, 12.0), egui::Sense::hover());
            for i in 0..24 {
                let w = r.width() / 24.0;
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        r.min + egui::vec2(i as f32 * w, 0.0),
                        egui::vec2(w + 0.5, r.height()),
                    ),
                    0.0,
                    ramp((i as f64 + 0.5) / 24.0),
                );
            }
            ui.label(format!("{hi:.1} {unit}"));
        });
    }
    let (xi, yi) = if k == 3 { state.pair } else { (0, 1) };
    let zi = if k == 3 { Some(3 - xi - yi) } else { None };

    let disp = |j: usize, v: f64| c.result.objectives[j].display(u, c.propeller, v);
    let (_, xu) = disp(xi, 0.0);
    let (_, yu) = disp(yi, 0.0);
    let pts: Vec<[f64; 2]> = c
        .result
        .front
        .iter()
        .map(|f| [disp(xi, f.values[xi]).0, disp(yi, f.values[yi]).0])
        .collect();
    let selected = state.selected;
    let mut picked: Option<usize> = None;
    let mut hovered: Option<usize> = None;

    ui.columns(2, |cols| {
        // Plot.
        let ui = &mut cols[0];
        ui.set_min_width(480.0_f32.min(ui.available_width()));
        let mut line: Vec<[f64; 2]> = pts.clone();
        if k == 2 {
            line.sort_by(|a, b| a[0].total_cmp(&b[0]));
        }
        let resp = crate::touch::plot_nav(crate::theme::gplot("pareto_plot"), ui.ctx(), false)
            .legend(Legend::default().position(egui_plot::Corner::RightTop))
            .x_axis_label(format!("{} ({xu})", c.result.objectives[xi].label()))
            .y_axis_label(format!("{} ({yu})", c.result.objectives[yi].label()))
            .height((ui.available_height() - 38.0).max(260.0))
            .show(ui, |pu| {
                if k == 2 {
                    pu.line(
                        Line::new("Pareto front", PlotPoints::from(line))
                            .color(FRONT_COLOR)
                            .width(1.5_f32),
                    );
                    pu.points(
                        Points::new("front points", PlotPoints::from(pts.clone()))
                            .color(FRONT_COLOR)
                            .radius(2.5_f32),
                    );
                } else if let Some(z) = zi {
                    let (lo, hi) = c
                        .result
                        .front
                        .iter()
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), f| {
                            (l.min(f.values[z]), h.max(f.values[z]))
                        });
                    const BINS: usize = 16;
                    let mut bins: Vec<Vec<[f64; 2]>> = vec![Vec::new(); BINS];
                    for (f, p) in c.result.front.iter().zip(&pts) {
                        let t = if hi > lo {
                            (f.values[z] - lo) / (hi - lo)
                        } else {
                            0.0
                        };
                        bins[((t * BINS as f64) as usize).min(BINS - 1)].push(*p);
                    }
                    for (b, v) in bins.into_iter().enumerate().filter(|(_, v)| !v.is_empty()) {
                        let t = (b as f64 + 0.5) / BINS as f64;
                        pu.points(
                            Points::new("", PlotPoints::from(v))
                                .color(ramp(t))
                                .radius(3.0_f32),
                        );
                    }
                }
                let sweep_pts: Vec<[f64; 2]> = c
                    .sweep
                    .iter()
                    .map(|w| [disp(xi, w.values[xi]).0, disp(yi, w.values[yi]).0])
                    .collect();
                pu.points(
                    Points::new("weighted-sum picks", PlotPoints::from(sweep_pts))
                        .shape(MarkerShape::Diamond)
                        .color(Color32::from_rgb(237, 201, 72))
                        .filled(false)
                        .radius(5.5_f32),
                );
                for (j, &i) in c.optima.iter().enumerate() {
                    pu.points(
                        Points::new(
                            format!("best {}", c.result.objectives[j].label()),
                            PlotPoints::from(vec![pts[i]]),
                        )
                        .shape(MarkerShape::Square)
                        .color(OBJ_COLORS[j])
                        .radius(6.5_f32),
                    );
                }
                if let Some(b) = c.result.best_score {
                    pu.points(
                        Points::new("best weighted score", PlotPoints::from(vec![pts[b]]))
                            .shape(MarkerShape::Asterisk)
                            .color(Color32::WHITE)
                            .radius(8.0_f32),
                    );
                }
                if let Some(s) = selected.filter(|s| *s < pts.len()) {
                    pu.points(
                        Points::new("selected", PlotPoints::from(vec![pts[s]]))
                            .shape(MarkerShape::Circle)
                            .color(Color32::from_rgb(255, 60, 60))
                            .filled(false)
                            .radius(9.0_f32),
                    );
                }
                crate::touch::plot_pan(pu);
                if let Some(p) = pu.pointer_coordinate() {
                    let b = pu.plot_bounds();
                    let scale = [b.max()[0] - b.min()[0], b.max()[1] - b.min()[1]];
                    hovered = nearest_point(&pts, [p.x, p.y], scale);
                }
            });
        if resp.response.hovered() {
            if let Some(h) = hovered {
                if resp.response.clicked() {
                    picked = Some(h);
                }
            }
        }
        // Touch and Pencil: the pointer is gone after the lift, so pick from the tap position.
        if crate::touch::is_touch() && picked.is_none() && resp.response.clicked() {
            if let Some(pos) = resp.response.interact_pointer_pos() {
                let r = crate::touch::pick_radius().max(14.0);
                let mut best: Option<(usize, f32)> = None;
                for (i, p) in pts.iter().enumerate() {
                    let d = resp
                        .transform
                        .position_from_point(&egui_plot::PlotPoint::new(p[0], p[1]))
                        .distance(pos);
                    if d <= r * 2.0 && best.is_none_or(|b| d < b.1) {
                        best = Some((i, d));
                    }
                }
                picked = best.map(|b| b.0);
            }
        }

        crate::plotshell::bar(ui, "pareto-front", resp.response.rect, || {
            let mut out = crate::plotshell::csv_row(&[
                format!("{} ({xu})", c.result.objectives[xi].label()),
                format!("{} ({yu})", c.result.objectives[yi].label()),
            ]);
            for p in &pts {
                out.push_str(&crate::plotshell::csv_row(&[
                    format!("{}", p[0]),
                    format!("{}", p[1]),
                ]));
            }
            out
        });

        // Details.
        let ui = &mut cols[1];
        egui::ScrollArea::vertical().show(ui, |ui| {
            let shown = picked
                .or(selected)
                .or(c.result.best_score)
                .unwrap_or(0)
                .min(c.result.front.len() - 1);
            let label = if picked.or(selected).is_some() {
                "Selected design"
            } else {
                if crate::touch::is_touch() {
                    "Best weighted-sum design (tap a point to select)"
                } else {
                    "Best weighted-sum design (click the plot to select)"
                }
            };
            ui.add(egui::Label::new(RichText::new(label).strong()).wrap());
            point_table(ui, &c.result.front[shown], sol, ctx, c, shown);
            if let (Some(h), true) = (hovered, picked.is_none()) {
                ui.add_space(4.0);
                ui.weak(format!(
                    "hover: front point {} of {}",
                    h + 1,
                    c.result.front.len()
                ));
            }
        });
    });
    if picked.is_some() {
        state.selected = picked;
    }
}

/// Design-space panel: range explored per variable, best value per metric, active constraints.
fn design_space_view(ui: &mut egui::Ui, space: Option<&DesignSpace>, u: UnitSystem) {
    let Some(d) = space else {
        ui.label("No feasible candidates, so there is no design space to summarise.");
        return;
    };
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.weak(format!(
            "{} feasible candidates of the trade study; ranges are only as fine as the [sweep] grid.",
            d.candidates
        ));
        ui.add_space(6.0);
        crate::theme::card(ui, "Range explored per design variable", |ui| {
            let (head, rows) = d.variable_table(u);
            table(ui, "ds_vars", &head, &rows);
        });
        ui.add_space(8.0);
        crate::theme::card(ui, "Best value per metric and active constraints", |ui| {
            let (head, rows) = d.metric_table(u);
            table(ui, "ds_metrics", &head, &rows);
        });
    });
}

fn table(ui: &mut egui::Ui, id: &str, head: &[String], rows: &[Vec<String>]) {
    egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| {
        egui::Grid::new(id)
            .striped(true)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                for h in head {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in rows {
                    for c in r {
                        ui.label(c);
                    }
                    ui.end_row();
                }
            });
    });
}

fn status_chip(ui: &mut egui::Ui, s: acd_core::decisions::DecisionStatus) {
    use acd_core::decisions::DecisionStatus as S;
    let p = crate::theme::pal(ui.ctx());
    let c = match s {
        S::Decided => p.good,
        S::Open => p.warn,
        S::Superseded => p.dim,
    };
    crate::controls::badge(ui, s.label(), c);
}

/// Read-only decision log (newest first) with a detail pane.
fn decisions_view(state: &mut State, ui: &mut egui::Ui, sol: &Solution) {
    let Some(log) = &sol.decisions else {
        ui.label("No [[decision]] entries in this project. Add them to the project file; see the help topic (?).");
        return;
    };
    ui.weak(format!(
        "{} decisions: {} decided, {} open, {} superseded. Read only: edit the [[decision]] tables in the project file.",
        log.entries.len(),
        log.decided,
        log.open,
        log.superseded
    ));
    ui.add_space(6.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::ScrollArea::horizontal()
            .id_salt("dec_list")
            .show(ui, |ui| {
                egui::Grid::new("dec_table")
                    .striped(true)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for h in ["Date", "Title", "Choice", "Status", "Affects"] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in &log.entries {
                            let e = &r.entry;
                            ui.label(&e.date);
                            let on = state.decision == Some(r.index);
                            if ui.selectable_label(on, &e.title).clicked() {
                                state.decision = Some(r.index);
                            }
                            ui.scope(|ui| {
                                ui.set_max_width(300.0);
                                ui.add(egui::Label::new(&e.choice).truncate());
                            });
                            status_chip(ui, e.status);
                            ui.label(e.affects.join(", "));
                            ui.end_row();
                        }
                    });
            });
        ui.add_space(8.0);
        let shown = state
            .decision
            .and_then(|i| log.entries.iter().find(|r| r.index == i))
            .or(log.entries.first());
        let Some(r) = shown else { return };
        let e = &r.entry;
        crate::theme::card(ui, "Decision", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&e.title).strong());
                status_chip(ui, e.status);
            });
            ui.weak(format!("{}  (entry {} in the file)", e.date, r.index));
            ui.add_space(6.0);
            ui.label(RichText::new("Choice").strong());
            ui.label(if e.choice.trim().is_empty() {
                "not yet made"
            } else {
                &e.choice
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Alternatives considered").strong());
            if e.alternatives.is_empty() {
                ui.weak("none recorded");
            }
            for a in &e.alternatives {
                ui.label(format!("- {a}"));
            }
            ui.add_space(6.0);
            ui.label(RichText::new("Rationale").strong());
            ui.label(if e.rationale.trim().is_empty() {
                "none recorded"
            } else {
                &e.rationale
            });
            if !e.affects.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new("Affects").strong());
                ui.label(e.affects.join(", "));
            }
        });
    });
}

fn point_table(
    ui: &mut egui::Ui,
    f: &FrontPoint,
    sol: &Solution,
    ctx: &Ctx,
    c: &Computed,
    idx: usize,
) {
    let u: UnitSystem = ctx.units;
    let cd = &f.candidate;
    egui::Grid::new("pareto_point")
        .striped(true)
        .num_columns(2)
        .show(ui, |ui| {
            let mut row = |a: String, b: String| {
                ui.label(a);
                ui.label(b);
                ui.end_row();
            };
            row(
                "Front point".into(),
                format!(
                    "{} of {}{}",
                    idx + 1,
                    c.result.front.len(),
                    if cd.on_boundary { " (on boundary)" } else { "" }
                ),
            );
            row("Wing loading W/S".into(), u.fmt(Dim::WingLoading, cd.ws));
            let (lk, label) = crate::tab_diagram::shown_loading(&sol.axis_label, u);
            row(label.to_string(), format!("{:.3}", cd.loading * lk));
            row("Takeoff weight".into(), u.fmt(Dim::Mass, cd.w0));
            row("Empty weight".into(), u.fmt(Dim::Mass, cd.empty));
            row("Fuel weight".into(), u.fmt(Dim::Mass, cd.fuel));
            row("Wing area".into(), u.fmt(Dim::Area, cd.wing_area));
            let (v, unit) = Metric::InstalledPower.display(u, c.propeller, cd.installed);
            row(
                if c.propeller {
                    "Installed power"
                } else {
                    "Installed thrust"
                }
                .into(),
                format!("{v:.1} {unit}"),
            );
            if let Some(s) = f.score {
                row("Weighted score (0 best)".into(), format!("{s:.3}"));
            }
        });
    ui.add_space(6.0);
    ui.label(RichText::new("Objective values").strong());
    for (j, m) in c.result.objectives.iter().enumerate() {
        let (v, unit) = m.display(u, c.propeller, f.values[j]);
        let best = c.result.front[c.optima[j]].values[j];
        ui.label(format!(
            "{}: {v:.2} {unit}  ({:+.1}% vs best)",
            m.label(),
            100.0 * (f.values[j] - best) / best.abs().max(f64::MIN_POSITIVE)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_picks_closest_with_scaling() {
        let pts = [[0.0, 0.0], [10.0, 0.0], [10.0, 1000.0]];
        assert_eq!(nearest_point(&pts, [9.0, 10.0], [10.0, 1000.0]), Some(1));
        assert_eq!(nearest_point(&pts, [9.0, 900.0], [10.0, 1000.0]), Some(2));
        assert_eq!(nearest_point(&[], [0.0, 0.0], [1.0, 1.0]), None);
        assert_eq!(nearest_point(&pts, [0.0, 0.0], [0.0, 0.0]), Some(0));
    }

    #[test]
    fn toggle_keeps_two_to_three() {
        let mut o = vec![Metric::TakeoffWeight, Metric::InstalledPower];
        toggle(&mut o, Metric::InstalledPower);
        assert_eq!(o.len(), 2);
        toggle(&mut o, Metric::WingArea);
        assert_eq!(o.len(), 3);
        toggle(&mut o, Metric::FuelWeight);
        assert_eq!(o.len(), 3);
        toggle(&mut o, Metric::WingArea);
        assert_eq!(o, vec![Metric::TakeoffWeight, Metric::InstalledPower]);
    }

    #[test]
    fn design_space_comes_from_the_same_candidates() {
        let p = Project::from_toml(include_str!("../../../examples/decisions_light.toml")).unwrap();
        let s = acd_core::solve(&p);
        let c = pareto::candidates(&p, &s);
        let d = acd_core::design_space::summarize(&s, &c, p.propulsion.is_propeller()).unwrap();
        assert_eq!(d.candidates, c.len());
        let (head, rows) = d.variable_table(UnitSystem::Si);
        assert_eq!(head.len(), 4 + d.metrics.len());
        assert_eq!(rows.len(), 2);
        assert!(s.decisions.is_some());
    }

    #[test]
    fn ramp_endpoints_differ() {
        assert_ne!(ramp(0.0), ramp(1.0));
        assert_eq!(ramp(-1.0), ramp(0.0));
    }

    #[test]
    fn signature_tracks_inputs() {
        let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let a = signature(
            &p,
            &[Metric::TakeoffWeight, Metric::FuelWeight],
            &[1.0, 1.0],
            10,
        );
        assert_eq!(
            a,
            signature(
                &p,
                &[Metric::TakeoffWeight, Metric::FuelWeight],
                &[1.0, 1.0],
                10
            )
        );
        assert_ne!(
            a,
            signature(
                &p,
                &[Metric::TakeoffWeight, Metric::FuelWeight],
                &[1.0, 0.5],
                10
            )
        );
        let mut q = p.clone();
        q.aero.cd0 += 0.001;
        assert_ne!(
            a,
            signature(
                &q,
                &[Metric::TakeoffWeight, Metric::FuelWeight],
                &[1.0, 1.0],
                10
            )
        );
    }
}
