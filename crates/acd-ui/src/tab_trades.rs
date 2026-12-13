//! Sensitivity tab: tornado chart, carpet plot and takeoff-weight growth factors, all computed on
//! background threads (`acd-trades`) with a progress bar and latest-wins cancellation.

use crate::{theme, Ctx};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use acd_trades::{
    carpet, get_param, growth, list_params, tornado, AxisSpec, Carpet, CarpetSpec, Driver, Growth,
    LimitSpec, Out, Progress, Tornado, TornadoOpts, DESIGN_LOADING, DESIGN_WS,
};
use eframe::egui::{self, vec2, Align2, Color32, FontId, RichText, Sense, Stroke};
use egui_plot::{Line, MarkerShape, Plot, PlotPoint, PlotPoints, Points, Text};
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

static LAST_TORNADO: std::sync::Mutex<Option<Arc<Tornado>>> = std::sync::Mutex::new(None);
static LAST_GROWTH: std::sync::Mutex<Option<Arc<Growth>>> = std::sync::Mutex::new(None);

/// The most recent tornado and growth results, for the Reports tab.
pub fn last_results() -> (Option<Arc<Tornado>>, Option<Arc<Growth>>) {
    (
        LAST_TORNADO.lock().ok().and_then(|g| g.clone()),
        LAST_GROWTH.lock().ok().and_then(|g| g.clone()),
    )
}

// ---------------------------------------------------------------------------------------------
// Background jobs.
// ---------------------------------------------------------------------------------------------

struct Done<T> {
    sig: u64,
    value: Result<Arc<T>, String>,
    ms: f64,
}

/// One background computation with latest-wins semantics.
struct Job<T> {
    tx: mpsc::Sender<(u64, Done<T>)>,
    rx: mpsc::Receiver<(u64, Done<T>)>,
    generation: u64,
    latest: Arc<AtomicU64>,
    running: bool,
    progress: Arc<Progress>,
    done: Option<Done<T>>,
}

impl<T: Send + Sync + 'static> Default for Job<T> {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Job {
            tx,
            rx,
            generation: 0,
            latest: Arc::new(AtomicU64::new(0)),
            running: false,
            progress: Arc::new(Progress::new()),
            done: None,
        }
    }
}

impl<T: Send + Sync + 'static> Job<T> {
    fn poll(&mut self) {
        while let Ok((g, d)) = self.rx.try_recv() {
            if g == self.generation {
                self.running = false;
                self.done = Some(d);
            }
        }
    }

    fn stale(&self, sig: u64) -> bool {
        self.done.as_ref().is_none_or(|d| d.sig != sig)
    }

    fn value(&self) -> Option<Arc<T>> {
        self.done
            .as_ref()
            .and_then(|d| d.value.as_ref().ok().cloned())
    }

    fn error(&self) -> Option<&str> {
        self.done
            .as_ref()
            .and_then(|d| d.value.as_ref().err().map(|s| s.as_str()))
    }

    /// Cancel any running computation and start `f`.
    fn spawn(
        &mut self,
        egui: egui::Context,
        sig: u64,
        f: impl FnOnce(&Progress) -> Result<T, String> + Send + 'static,
    ) {
        self.progress.cancel.store(true, Ordering::Relaxed);
        self.progress = Arc::new(Progress::new());
        self.generation += 1;
        self.latest.store(self.generation, Ordering::SeqCst);
        self.running = true;
        let (g, tx, progress, latest) = (
            self.generation,
            self.tx.clone(),
            self.progress.clone(),
            self.latest.clone(),
        );
        std::thread::Builder::new()
            .name("trades".into())
            .spawn(move || {
                let t0 = Instant::now();
                let value = f(&progress).map(Arc::new);
                if latest.load(Ordering::SeqCst) == g {
                    let _ = tx.send((
                        g,
                        Done {
                            sig,
                            value,
                            ms: t0.elapsed().as_secs_f64() * 1e3,
                        },
                    ));
                    egui.request_repaint();
                }
            })
            .expect("spawn trades thread");
    }
}

// ---------------------------------------------------------------------------------------------
// Settings and presets.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum View {
    Tornado,
    Carpet,
    Growth,
}

const GROUPS: [&str; 5] = [
    "Aerodynamics",
    "Propulsion",
    "Masses",
    "Mission",
    "Constraints",
];

#[derive(Clone, Debug, PartialEq)]
struct AxisUi {
    id: String,
    /// Half-width of the range, percent of the baseline value.
    span_pct: f64,
    n: usize,
}

#[derive(Clone, Debug)]
struct Preset {
    name: String,
    a: AxisUi,
    b: AxisUi,
    x: Out,
    y: Out,
    objective: Out,
}

const BUILTIN: [&str; 4] = [
    "T/W against W/S",
    "Cruise L/D and SFC",
    "Induced and parasite drag",
    "Payload and range",
];

/// Built-in carpet presets; some depend on what the project contains.
fn builtin(name: &str, p: &Project) -> Option<Preset> {
    let ax = |id: &str, span: f64, n: usize| AxisUi {
        id: id.into(),
        span_pct: span,
        n,
    };
    let pr = |a, b, x, y| Preset {
        name: name.into(),
        a,
        b,
        x,
        y,
        objective: Out::W0,
    };
    match name {
        "T/W against W/S" => Some(pr(
            ax(DESIGN_WS, 25.0, 5),
            ax(DESIGN_LOADING, 30.0, 5),
            Out::WingLoading,
            Out::Loading,
        )),
        "Cruise L/D and SFC" => Some(pr(
            ax("aero.ld_factor", 15.0, 4),
            ax("mission.sfc_factor", 15.0, 4),
            Out::Loading,
            Out::W0,
        )),
        "Induced and parasite drag" => {
            let (c, k) = if get_param(p, "buildup.aspect_ratio").is_some() {
                ("buildup.aspect_ratio", "buildup.leakage_fraction")
            } else {
                ("aero.k1", "aero.cd0")
            };
            Some(pr(ax(c, 20.0, 4), ax(k, 20.0, 4), Out::Fuel, Out::W0))
        }
        "Payload and range" => {
            let range = list_params(p)
                .into_iter()
                .find(|q| q.id.ends_with(".range"))?;
            Some(pr(
                ax("mass.payload", 30.0, 4),
                ax(&range.id, 30.0, 4),
                Out::Fuel,
                Out::W0,
            ))
        }
        _ => None,
    }
}

fn preset_to_json(p: &Preset) -> Value {
    json!({
        "name": p.name, "x": p.x.key(), "y": p.y.key(), "objective": p.objective.key(),
        "a": {"id": p.a.id, "span_pct": p.a.span_pct, "n": p.a.n},
        "b": {"id": p.b.id, "span_pct": p.b.span_pct, "n": p.b.n},
    })
}

fn preset_from_json(v: &Value) -> Option<Preset> {
    let axis = |k: &str| -> Option<AxisUi> {
        let a = v.get(k)?;
        Some(AxisUi {
            id: a.get("id")?.as_str()?.to_string(),
            span_pct: a.get("span_pct")?.as_f64()?,
            n: a.get("n")?.as_u64()? as usize,
        })
    };
    let out = |k: &str| Out::parse(v.get(k)?.as_str()?);
    Some(Preset {
        name: v.get("name")?.as_str()?.to_string(),
        a: axis("a")?,
        b: axis("b")?,
        x: out("x")?,
        y: out("y")?,
        objective: out("objective")?,
    })
}

fn presets_file() -> Option<std::path::PathBuf> {
    let (a, x, h) = (
        std::env::var("APPDATA").ok(),
        std::env::var("XDG_CONFIG_HOME").ok(),
        std::env::var("HOME").ok(),
    );
    theme::config_dir_from(a.as_deref(), x.as_deref(), h.as_deref())
        .map(|d| d.join("trade_presets.json"))
}

fn load_presets() -> Vec<Preset> {
    presets_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Vec<Value>>(&t).ok())
        .map(|v| v.iter().filter_map(preset_from_json).collect())
        .unwrap_or_default()
}

fn save_presets(p: &[Preset]) {
    if let Some(f) = presets_file() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let v: Vec<Value> = p.iter().map(preset_to_json).collect();
        let _ = std::fs::write(f, serde_json::to_string_pretty(&v).unwrap_or_default());
    }
}

pub struct State {
    view: View,
    live: bool,
    // Tornado.
    pct: f64,
    sort: Out,
    groups: [bool; 5],
    top_n: usize,
    hold_design: bool,
    multipliers: bool,
    tornado: Job<Tornado>,
    selected: Option<usize>,
    // Carpet.
    cp: Preset,
    limit_on: bool,
    limit_out: Out,
    limit_val: f64,
    carpet: Job<Carpet>,
    hover_cell: Option<usize>,
    show_table: bool,
    // Growth.
    growth: Job<Growth>,
    // Presets.
    user_presets: Vec<Preset>,
    preset_name: String,
    status: String,
}

impl Default for State {
    fn default() -> Self {
        let mut s = State {
            // ACD_TRADES_VIEW=carpet|growth opens that view (used for documentation screenshots).
            view: match std::env::var("ACD_TRADES_VIEW").as_deref() {
                Ok("carpet") | Ok("carpet-tw") => View::Carpet,
                Ok("growth") => View::Growth,
                _ => View::Tornado,
            },
            live: true,
            pct: 10.0,
            sort: Out::W0,
            groups: [true; 5],
            top_n: 14,
            hold_design: false,
            multipliers: false,
            tornado: Job::default(),
            selected: None,
            cp: Preset {
                name: String::new(),
                a: AxisUi {
                    id: "aero.ld_factor".into(),
                    span_pct: 15.0,
                    n: 4,
                },
                b: AxisUi {
                    id: "mission.sfc_factor".into(),
                    span_pct: 15.0,
                    n: 4,
                },
                x: Out::Loading,
                y: Out::W0,
                objective: Out::W0,
            },
            limit_on: false,
            limit_out: Out::W0,
            limit_val: 0.0,
            carpet: Job::default(),
            hover_cell: None,
            show_table: false,
            growth: Job::default(),
            user_presets: load_presets(),
            preset_name: String::new(),
            status: String::new(),
        };
        if std::env::var("ACD_TRADES_VIEW").as_deref() == Ok("carpet-tw") {
            s.cp.a = AxisUi {
                id: DESIGN_WS.into(),
                span_pct: 25.0,
                n: 5,
            };
            s.cp.b = AxisUi {
                id: DESIGN_LOADING.into(),
                span_pct: 30.0,
                n: 5,
            };
            s.cp.x = Out::WingLoading;
            s.cp.y = Out::Loading;
        }
        s
    }
}

// ---------------------------------------------------------------------------------------------
// Helpers.
// ---------------------------------------------------------------------------------------------

fn sig_of(parts: &[String]) -> u64 {
    let mut h = DefaultHasher::new();
    for p in parts {
        p.hash(&mut h);
    }
    h.finish()
}

fn project_key(p: &Project) -> String {
    toml::to_string(p).unwrap_or_default()
}

/// `value unit` for a metric.
fn fmt_out(o: Out, u: UnitSystem, prop: bool, si: f64) -> String {
    let (v, unit) = o.display(u, prop, si);
    if unit.is_empty() {
        theme::fmt_num(v)
    } else {
        format!("{} {unit}", theme::fmt_num(v))
    }
}

fn fmt_param(dim: Option<Dim>, u: UnitSystem, si: f64) -> String {
    match dim {
        Some(Dim::Time) if si.abs() < 3600.0 => format!("{} s", theme::fmt_num(si)),
        Some(d) => {
            let (v, unit) = u.show(d, si);
            format!("{} {unit}", theme::fmt_num(v))
        }
        None => theme::fmt_num(si),
    }
}

fn pct_text(v: f64) -> String {
    format!("{v:+.1}%")
}

/// Display value of a metric, as a plain number (for plot coordinates).
fn disp(o: Out, u: UnitSystem, prop: bool, si: f64) -> f64 {
    o.display(u, prop, si).0
}

fn axis_label(o: Out, u: UnitSystem, prop: bool) -> String {
    let unit = o.display(u, prop, 1.0).1;
    if unit.is_empty() {
        o.label().to_string()
    } else {
        format!("{} ({unit})", o.label())
    }
}

fn export(state: &mut State, name: &str, text: String) {
    #[cfg(windows)]
    let path = rfd::FileDialog::new().set_file_name(name).save_file();
    #[cfg(not(windows))]
    let path = Some(std::path::PathBuf::from(name));
    if let Some(p) = path {
        state.status = match std::fs::write(&p, text) {
            Ok(()) => format!("Wrote {}", p.display()),
            Err(e) => format!("Cannot write {}: {e}", p.display()),
        };
    }
}

/// Outputs worth choosing as a plot or objective axis.
const AXIS_OUTS: [Out; 9] = [
    Out::W0,
    Out::Fuel,
    Out::Empty,
    Out::WingArea,
    Out::Installed,
    Out::WingLoading,
    Out::Loading,
    Out::Cost,
    Out::CruiseLd,
];

fn out_combo(ui: &mut egui::Ui, id: &str, label: &str, v: &mut Out) -> bool {
    let before = *v;
    ui.horizontal(|ui| {
        if !label.is_empty() {
            ui.label(RichText::new(label).small().weak());
        }
        egui::ComboBox::from_id_salt(id)
            .selected_text(v.label())
            .width(140.0)
            .show_ui(ui, |ui| {
                for o in AXIS_OUTS {
                    ui.selectable_value(v, o, o.label());
                }
            });
    });
    *v != before
}

// ---------------------------------------------------------------------------------------------
// Entry point.
// ---------------------------------------------------------------------------------------------

pub fn show(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    state.tornado.poll();
    state.carpet.poll();
    state.growth.poll();
    if let Ok(mut g) = LAST_TORNADO.lock() {
        *g = state.tornado.value();
    }
    if let Ok(mut g) = LAST_GROWTH.lock() {
        *g = state.growth.value();
    }
    let Some(sol) = ctx.solution else {
        ui.label("Waiting for the first solve.");
        return;
    };
    let pal = theme::pal(ui.ctx());
    ui.horizontal(|ui| {
        for (v, name) in [
            (View::Tornado, "Tornado"),
            (View::Carpet, "Carpet plot"),
            (View::Growth, "What drives weight"),
        ] {
            if ui
                .selectable_label(state.view == v, RichText::new(name).strong())
                .clicked()
            {
                state.view = v;
            }
        }
        ui.separator();
        ui.checkbox(&mut state.live, "live")
            .on_hover_text("Recompute automatically when the project or a setting changes");
        let busy = state.tornado.running || state.carpet.running || state.growth.running;
        if busy {
            let (job_f, label) = match state.view {
                View::Tornado => (state.tornado.progress.fraction(), "tornado"),
                View::Carpet => (state.carpet.progress.fraction(), "carpet"),
                View::Growth => (state.growth.progress.fraction(), "growth factors"),
            };
            ui.add(
                egui::ProgressBar::new(job_f)
                    .desired_width(120.0)
                    .animate(true),
            );
            ui.label(RichText::new(format!("computing {label}")).small().weak());
            if ui.small_button("Cancel").clicked() {
                state.tornado.progress.cancel.store(true, Ordering::Relaxed);
                state.carpet.progress.cancel.store(true, Ordering::Relaxed);
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(60));
        }
        crate::help::tip(ui, "trades.overview");
        if !state.status.is_empty() {
            ui.label(RichText::new(&state.status).small().color(pal.dim));
        }
    });
    ui.add_space(4.0);
    let pkey = project_key(ctx.project);
    match state.view {
        View::Tornado => tornado_view(state, ui, ctx, &pkey),
        View::Carpet => carpet_view(state, ui, ctx, sol, &pkey),
        View::Growth => growth_view(state, ui, ctx, &pkey),
    }
}

// ---------------------------------------------------------------------------------------------
// Tornado.
// ---------------------------------------------------------------------------------------------

fn tornado_view(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx, pkey: &str) {
    let (u, prop) = (ctx.units, ctx.project.propulsion.is_propeller());
    let pal = theme::pal(ui.ctx());
    let mut changed = false;
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Change every input by").strong());
            for p in [5.0, 10.0, 20.0] {
                if ui.selectable_label((state.pct - p).abs() < 1e-9, format!("±{p:.0}%")).clicked() {
                    state.pct = p;
                    changed = true;
                }
            }
            changed |= ui
                .add(egui::DragValue::new(&mut state.pct).range(1.0..=50.0).speed(0.2).suffix(" %"))
                .changed();
            ui.separator();
            ui.label("rank by");
            let mut s = state.sort;
            out_combo(ui, "tor_sort", "", &mut s);
            state.sort = s;
            ui.separator();
            changed |= ui
                .checkbox(&mut state.hold_design, "hold W/S and T/W")
                .on_hover_text("Off: re-optimise the design point for every case (what changes in the end). On: only the weight closure responds, as in the growth-factor definitions.")
                .changed();
            changed |= ui
                .checkbox(&mut state.multipliers, "L/D and SFC multipliers")
                .on_hover_text("Add whole-polar L/D and all-segment SFC multipliers as inputs")
                .changed();
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Groups").small().weak());
            for (i, g) in GROUPS.iter().enumerate() {
                ui.toggle_value(&mut state.groups[i], *g);
            }
            ui.separator();
            ui.add(egui::Slider::new(&mut state.top_n, 5..=60).text("rows"));
        });
    });
    ui.add_space(6.0);

    let hold = state.hold_design;
    let (pct, mult) = (state.pct, state.multipliers);
    let sig = sig_of(&[pkey.into(), format!("{pct}{hold}{mult}")]);
    let stale = state.tornado.stale(sig);
    if stale
        && !state.tornado.running
        && (state.live || state.tornado.done.is_none())
        && state.tornado.generation == state.tornado.latest.load(Ordering::SeqCst)
    {
        let p = ctx.project.clone();
        let seed = ctx
            .solution
            .and_then(|s| s.design.as_ref())
            .map(|d| (d.ws, d.loading));
        state.tornado.spawn(ui.ctx().clone(), sig, move |prog| {
            let mode = match (hold, seed) {
                (true, Some((ws, l))) => acd_trades::DesignMode::Fixed {
                    ws: Some(ws),
                    loading: Some(l),
                },
                _ => acd_trades::DesignMode::Optimum,
            };
            let opts = TornadoOpts {
                delta: pct / 100.0,
                include_virtual: mult,
                mode,
                ..Default::default()
            };
            tornado(&p, &opts, Some(prog)).map_err(|e| e.to_string())
        });
        state.selected = None;
    } else if changed && !state.live && stale {
        // Not live: leave the old result and mark it out of date below.
    }
    if let Some(e) = state.tornado.error() {
        ui.colored_label(pal.bad, e);
        return;
    }
    let Some(t) = state.tornado.value() else {
        if !state.tornado.running {
            ui.label("Computing the tornado.");
        }
        return;
    };
    if stale {
        ui.horizontal(|ui| {
            ui.colored_label(pal.warn, "Out of date. ");
            if ui.button("Recompute").clicked() {
                state.tornado.done = None;
            }
        });
    }
    let sort = state.sort;
    let mut rows: Vec<usize> = (0..t.entries.len())
        .filter(|&i| {
            let g = t.entries[i].param.group;
            GROUPS
                .iter()
                .position(|x| *x == g)
                .is_none_or(|k| state.groups[k])
        })
        .collect();
    rows.sort_by(|&a, &b| {
        t.entries[b]
            .effect(sort)
            .swing()
            .total_cmp(&t.entries[a].effect(sort).swing())
    });
    rows.truncate(state.top_n);

    // Summary line.
    ui.horizontal_wrapped(|ui| {
        let b = &t.base;
        for (o, name) in [
            (Out::W0, "takeoff"),
            (Out::Fuel, "fuel"),
            (Out::WingArea, "wing area"),
            (Out::WingLoading, "W/S"),
            (Out::Loading, "T/W"),
        ] {
            ui.label(RichText::new(format!("{name} {}", fmt_out(o, u, prop, b.get(o)))).small());
            ui.label(RichText::new("·").weak());
        }
        ui.label(
            RichText::new(format!(
                "{} inputs, {:.0} ms",
                t.entries.len(),
                state.tornado.done.as_ref().map_or(0.0, |d| d.ms)
            ))
            .small()
            .weak(),
        );
        let (csv, json) = (
            t.to_csv(),
            serde_json::to_string_pretty(&*t).unwrap_or_default(),
        );
        if ui.small_button("Export CSV").clicked() {
            export(state, "tornado.csv", csv);
        }
        if ui.small_button("Export JSON").clicked() {
            export(state, "tornado.json", json);
        }
    });
    theme::caption(
        ui,
        &format!(
            "Bars show the change of {} when an input is lowered (blue) or raised (orange) by {:.0} percent. Hover for values and units; click a row for every metric.",
            sort.label(),
            t.delta * 100.0
        ),
        "trades.tornado",
    );

    // Chart.
    let row_h = 26.0;
    let avail = ui.available_width();
    let label_w = (avail * 0.34).clamp(180.0, 340.0);
    let right_w = 78.0;
    let scale_max = rows
        .iter()
        .flat_map(|&i| {
            let e = t.entries[i].effect(sort);
            [e.low, e.high]
                .into_iter()
                .flatten()
                .map(move |v: f64| (100.0 * (v / e.base - 1.0)).abs())
        })
        .fold(1.0_f64, f64::max);
    let scale_max = nice_ceil(scale_max);
    let detail_h = if state.selected.is_some() { 150.0 } else { 0.0 };
    let h = (ui.available_height() - detail_h - 10.0).max(160.0);
    let mut clicked: Option<usize> = None;
    egui::ScrollArea::vertical()
        .max_height(h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let bars_w = (avail - label_w - right_w - 24.0).max(120.0);
            // Axis header.
            let (head, _) = ui.allocate_exact_size(vec2(avail - 12.0, 18.0), Sense::hover());
            let cx = head.min.x + label_w + bars_w / 2.0;
            let sx = (bars_w / 2.0) as f64 / scale_max;
            for k in -2..=2 {
                let v = scale_max * k as f64 / 2.0;
                ui.painter().text(
                    egui::pos2(cx + (v * sx) as f32, head.center().y),
                    Align2::CENTER_CENTER,
                    format!("{v:+.0}%").replace("+0%", "0%"),
                    FontId::proportional(10.5),
                    pal.dim,
                );
            }
            for (rank, &i) in rows.iter().enumerate() {
                let e = &t.entries[i];
                let ef = e.effect(sort);
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(avail - 12.0, row_h), Sense::click());
                let sel = state.selected == Some(i);
                if resp.hovered() || sel {
                    ui.painter().rect_filled(rect, 4.0, pal.card_hover);
                }
                let cy = rect.center().y;
                // Label and baseline value.
                ui.painter().text(
                    egui::pos2(rect.min.x + 6.0, cy),
                    Align2::LEFT_CENTER,
                    format!("{}. {}", rank + 1, e.param.label),
                    FontId::proportional(12.5),
                    pal.text,
                );
                ui.painter().text(
                    egui::pos2(rect.min.x + label_w - 6.0, cy),
                    Align2::RIGHT_CENTER,
                    fmt_param(e.param.dim, u, e.param.value),
                    FontId::proportional(11.0),
                    pal.dim,
                );
                let cxr = rect.min.x + label_w + bars_w / 2.0;
                ui.painter().line_segment(
                    [
                        egui::pos2(cxr, rect.min.y + 2.0),
                        egui::pos2(cxr, rect.max.y - 2.0),
                    ],
                    Stroke::new(1.0_f32, pal.border),
                );
                for (v, ok, col) in [
                    (ef.low, e.low_ok, theme::series_color(0)),
                    (ef.high, e.high_ok, theme::series_color(1)),
                ] {
                    let Some(v) = v.filter(|_| ok) else {
                        ui.painter().text(
                            egui::pos2(cxr + 4.0, cy),
                            Align2::LEFT_CENTER,
                            "n/a",
                            FontId::proportional(10.0),
                            pal.dim,
                        );
                        continue;
                    };
                    let rel = 100.0 * (v / ef.base - 1.0);
                    let w = (rel * sx) as f32;
                    let (x0, x1) = if w >= 0.0 {
                        (cxr, cxr + w)
                    } else {
                        (cxr + w, cxr)
                    };
                    let bar = egui::Rect::from_min_max(
                        egui::pos2(x0, cy - 7.0),
                        egui::pos2(x1.max(x0 + 1.0), cy + 7.0),
                    );
                    ui.painter().rect_filled(bar, 3.0, col);
                    let (tx, al) = if w >= 0.0 {
                        (x1 + 4.0, Align2::LEFT_CENTER)
                    } else {
                        (x0 - 4.0, Align2::RIGHT_CENTER)
                    };
                    ui.painter().text(
                        tx_pos(tx, cy),
                        al,
                        pct_text(rel),
                        FontId::proportional(10.5),
                        pal.dim,
                    );
                }
                ui.painter().text(
                    egui::pos2(rect.max.x - 4.0, cy),
                    Align2::RIGHT_CENTER,
                    ef.elasticity
                        .map_or("ε n/a".into(), |e| format!("ε {e:+.2}")),
                    FontId::monospace(11.5),
                    pal.text,
                );
                if resp.clicked() {
                    clicked = Some(i);
                }
                resp.on_hover_ui_at_pointer(|ui| entry_tooltip(ui, e, sort, u, prop));
            }
        });
    if let Some(i) = clicked {
        state.selected = if state.selected == Some(i) {
            None
        } else {
            Some(i)
        };
    }
    if let Some(i) = state.selected.filter(|i| *i < t.entries.len()) {
        ui.add_space(6.0);
        theme::card_frame(ui.ctx()).show(ui, |ui| detail_table(ui, &t.entries[i], u, prop));
    }
}

fn tx_pos(x: f32, y: f32) -> egui::Pos2 {
    egui::pos2(x, y)
}

fn nice_ceil(v: f64) -> f64 {
    for s in [
        2.0, 5.0, 10.0, 20.0, 30.0, 50.0, 100.0, 200.0, 500.0, 1000.0,
    ] {
        if v <= s {
            return s;
        }
    }
    (v / 100.0).ceil() * 100.0
}

fn entry_tooltip(
    ui: &mut egui::Ui,
    e: &acd_trades::TornadoEntry,
    o: Out,
    u: UnitSystem,
    prop: bool,
) {
    let ef = e.effect(o);
    ui.set_max_width(360.0);
    ui.label(RichText::new(&e.param.label).strong());
    ui.label(
        RichText::new(format!(
            "input: {} (low), {} (base), {} (high)",
            fmt_param(e.param.dim, u, e.low_x),
            fmt_param(e.param.dim, u, e.param.value),
            fmt_param(e.param.dim, u, e.high_x)
        ))
        .small(),
    );
    let side = |v: Option<f64>| v.map_or("no design".to_string(), |v| fmt_out(o, u, prop, v));
    ui.label(format!(
        "{}: {} (low)  ·  {} (base)  ·  {} (high)",
        o.label(),
        side(ef.low),
        fmt_out(o, u, prop, ef.base),
        side(ef.high)
    ));
    if let Some(el) = ef.elasticity {
        ui.label(format!(
            "elasticity {el:+.3}: 1 % more of this input gives {el:+.2} % in {}",
            o.label()
        ));
    }
    ui.label(
        RichText::new(format!("group: {}", e.param.group))
            .small()
            .weak(),
    );
}

fn detail_table(ui: &mut egui::Ui, e: &acd_trades::TornadoEntry, u: UnitSystem, prop: bool) {
    ui.label(RichText::new(format!("{}  ({})", e.param.label, e.param.id)).strong());
    egui::Grid::new("tor_detail")
        .num_columns(5)
        .spacing([16.0, 3.0])
        .striped(true)
        .show(ui, |ui| {
            for h in ["metric", "low input", "base", "high input", "elasticity"] {
                ui.label(RichText::new(h).small().weak());
            }
            ui.end_row();
            for o in AXIS_OUTS {
                let f = e.effect(o);
                ui.label(o.label());
                for v in [f.low, Some(f.base), f.high] {
                    ui.label(v.map_or("–".into(), |v| fmt_out(o, u, prop, v)));
                }
                ui.label(f.elasticity.map_or("–".into(), |x| format!("{x:+.3}")));
                ui.end_row();
            }
        });
}

// ---------------------------------------------------------------------------------------------
// Carpet.
// ---------------------------------------------------------------------------------------------

struct PickItem {
    id: String,
    label: String,
    group: &'static str,
}

fn pick_items(p: &Project) -> Vec<PickItem> {
    let mut v: Vec<PickItem> = vec![
        PickItem {
            id: DESIGN_WS.into(),
            label: "wing loading W/S".into(),
            group: "Design point (pins the design instead of re-optimising)",
        },
        PickItem {
            id: DESIGN_LOADING.into(),
            label: "T/W or P/W".into(),
            group: "Design point (pins the design instead of re-optimising)",
        },
    ];
    v.extend(
        list_params(p)
            .into_iter()
            .filter(|q| q.value != 0.0)
            .map(|q| PickItem {
                id: q.id,
                label: q.label,
                group: q.group,
            }),
    );
    v
}

fn axis_picker(ui: &mut egui::Ui, salt: &str, ax: &mut AxisUi, items: &[PickItem]) -> bool {
    let before = ax.clone();
    let cur = items
        .iter()
        .find(|i| i.id == ax.id)
        .map_or(ax.id.as_str(), |i| i.label.as_str());
    egui::ComboBox::from_id_salt(salt)
        .selected_text(cur)
        .width(250.0)
        .height(360.0)
        .show_ui(ui, |ui| {
            let mut last = "";
            for i in items {
                if i.group != last {
                    ui.label(RichText::new(i.group).small().strong().weak());
                    last = i.group;
                }
                ui.selectable_value(&mut ax.id, i.id.clone(), &i.label);
            }
        });
    ui.add(
        egui::DragValue::new(&mut ax.span_pct)
            .range(1.0..=90.0)
            .speed(0.3)
            .prefix("±")
            .suffix(" %"),
    );
    ui.add(
        egui::DragValue::new(&mut ax.n)
            .range(2..=12)
            .prefix("levels "),
    );
    *ax != before
}

fn baseline_of(id: &str, p: &Project, sol: &acd_core::Solution) -> Option<f64> {
    match id {
        DESIGN_WS => sol.design.as_ref().map(|d| d.ws),
        DESIGN_LOADING => sol.design.as_ref().map(|d| d.loading),
        _ => get_param(p, id).or(match id {
            "aero.ld_factor" | "mission.sfc_factor" => Some(1.0),
            _ => None,
        }),
    }
}

fn carpet_view(
    state: &mut State,
    ui: &mut egui::Ui,
    ctx: &Ctx,
    sol: &acd_core::Solution,
    pkey: &str,
) {
    let (u, prop) = (ctx.units, ctx.project.propulsion.is_propeller());
    let pal = theme::pal(ui.ctx());
    let items = pick_items(ctx.project);
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Preset").strong());
            for n in BUILTIN {
                if builtin(n, ctx.project).is_some() && ui.button(n).clicked() {
                    if let Some(p) = builtin(n, ctx.project) {
                        state.cp = p;
                    }
                }
            }
            let mut apply: Option<Preset> = None;
            let mut delete: Option<usize> = None;
            for (i, p) in state.user_presets.iter().enumerate() {
                let r = ui
                    .button(RichText::new(&p.name).italics())
                    .on_hover_text("Your preset. Right-click to delete.");
                if r.clicked() {
                    apply = Some(p.clone());
                }
                if r.secondary_clicked() {
                    delete = Some(i);
                }
            }
            if let Some(p) = apply {
                state.cp = p;
            }
            if let Some(i) = delete {
                state.user_presets.remove(i);
                save_presets(&state.user_presets);
            }
            ui.separator();
            ui.add(
                egui::TextEdit::singleline(&mut state.preset_name)
                    .hint_text("name")
                    .desired_width(90.0),
            );
            if ui
                .add_enabled(
                    !state.preset_name.trim().is_empty(),
                    egui::Button::new("Save preset"),
                )
                .clicked()
            {
                let mut p = state.cp.clone();
                p.name = state.preset_name.trim().to_string();
                state.user_presets.retain(|x| x.name != p.name);
                state.user_presets.push(p);
                save_presets(&state.user_presets);
                state.preset_name.clear();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Curves of constant").small().weak());
            axis_picker(ui, "cp_a", &mut state.cp.a, &items);
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Along each curve").small().weak());
            axis_picker(ui, "cp_b", &mut state.cp.b, &items);
        });
        ui.horizontal_wrapped(|ui| {
            out_combo(ui, "cp_x", "x axis", &mut state.cp.x);
            out_combo(ui, "cp_y", "y axis", &mut state.cp.y);
            out_combo(ui, "cp_obj", "optimum minimises", &mut state.cp.objective);
            ui.separator();
            ui.checkbox(&mut state.limit_on, "limit");
            if state.limit_on {
                out_combo(ui, "cp_lim", "", &mut state.limit_out);
                ui.label("≤");
                ui.add(egui::DragValue::new(&mut state.limit_val).speed(10.0));
                ui.label(
                    RichText::new(state.limit_out.display(u, prop, 1.0).1)
                        .small()
                        .weak(),
                );
            }
        });
    });
    ui.add_space(6.0);

    // Build the spec (display-unit limit back to SI).
    let (a, b) = (state.cp.a.clone(), state.cp.b.clone());
    let (Some(ba), Some(bb)) = (
        baseline_of(&a.id, ctx.project, sol),
        baseline_of(&b.id, ctx.project, sol),
    ) else {
        ui.colored_label(pal.warn, "One of the chosen inputs no longer exists in this project. Pick another or load a preset.");
        return;
    };
    if a.id == b.id {
        ui.colored_label(pal.warn, "Pick two different inputs.");
        return;
    }
    let mut spec = CarpetSpec::new(
        AxisSpec::around(&a.id, ba, a.span_pct / 100.0, a.n),
        AxisSpec::around(&b.id, bb, b.span_pct / 100.0, b.n),
    );
    spec.x = state.cp.x;
    spec.y = state.cp.y;
    spec.objective = state.cp.objective;
    if state.limit_on {
        let k = state.limit_out.display(u, prop, 1.0).0;
        if k != 0.0 {
            spec.limits.push(LimitSpec {
                out: state.limit_out,
                min: None,
                max: Some(state.limit_val / k),
            });
        }
    }
    let sig = sig_of(&[pkey.into(), format!("{spec:?}")]);
    let stale = state.carpet.stale(sig);
    if stale && !state.carpet.running && (state.live || state.carpet.done.is_none()) {
        let p = ctx.project.clone();
        let sp = spec.clone();
        state.carpet.spawn(ui.ctx().clone(), sig, move |prog| {
            carpet(&p, &sp, Some(prog)).map_err(|e| e.to_string())
        });
        state.hover_cell = None;
    }
    if let Some(e) = state.carpet.error() {
        ui.colored_label(pal.bad, e);
        return;
    }
    let Some(c) = state.carpet.value() else {
        if !state.carpet.running {
            ui.label("Press Recompute to draw the carpet.");
        }
        return;
    };
    if stale {
        ui.horizontal(|ui| {
            ui.colored_label(pal.warn, "Out of date. ");
            if ui.button("Recompute").clicked() {
                state.carpet.done = None;
            }
        });
    }
    let params = list_params(ctx.project);
    let dim_of = |id: &str| {
        params
            .iter()
            .find(|q| q.id == id)
            .and_then(|q| q.dim)
            .or(if id == DESIGN_WS {
                Some(Dim::WingLoading)
            } else {
                None
            })
    };
    let label_of = |id: &str| {
        items
            .iter()
            .find(|i| i.id == id)
            .map_or(id.to_string(), |i| i.label.clone())
    };
    let (da, db) = (dim_of(&a.id), dim_of(&b.id));
    // Legend and summary.
    ui.horizontal_wrapped(|ui| {
        swatch(ui, theme::series_color(0));
        ui.label(RichText::new(format!("constant {}", label_of(&a.id))).small());
        swatch(ui, theme::series_color(1));
        ui.label(RichText::new(format!("constant {}", label_of(&b.id))).small());
        swatch(ui, pal.good);
        ui.label(RichText::new("optimum").small());
        swatch(ui, pal.bad);
        ui.label(RichText::new("infeasible").small());
        ui.label(
            RichText::new(format!(
                "{} of {} cells feasible · {:.0} ms",
                c.feasible_count(),
                c.cells.len(),
                state.carpet.done.as_ref().map_or(0.0, |d| d.ms)
            ))
            .small()
            .weak(),
        );
    });
    if let Some(oi) = c.optimum {
        let cell = &c.cells[oi];
        if let Some(o) = &cell.outputs {
            ui.label(
                RichText::new(format!(
                    "Optimum: {} = {}, {} = {}: {} = {}",
                    label_of(&a.id),
                    fmt_param(da, u, cell.a),
                    label_of(&b.id),
                    fmt_param(db, u, cell.b),
                    c.spec.objective.label(),
                    fmt_out(c.spec.objective, u, prop, o.get(c.spec.objective))
                ))
                .strong()
                .color(pal.good),
            );
        }
    } else {
        ui.colored_label(
            pal.bad,
            "No feasible cell: widen the ranges or relax a constraint or limit.",
        );
    }
    theme::caption(
        ui,
        "Each blue curve holds the first input fixed and sweeps the second; each orange curve does the opposite. Crosses are cells with no feasible design or a missed constraint or limit.",
        "trades.carpet",
    );

    let (xo, yo) = (c.spec.x, c.spec.y);
    let mut hover = None;
    let h = (ui.available_height() - if state.show_table { 170.0 } else { 56.0 }).max(240.0);
    let plot = Plot::new("carpet_plot")
        .x_axis_label(axis_label(xo, u, prop))
        .y_axis_label(axis_label(yo, u, prop))
        .height(h)
        .allow_scroll(false)
        .show(ui, |pu| {
            let to = |c: &acd_trades::CarpetCell| {
                c.outputs
                    .as_ref()
                    .map(|o| [disp(xo, u, prop, o.get(xo)), disp(yo, u, prop, o.get(yo))])
            };
            for ia in 0..c.a_levels.len() {
                let pts: Vec<[f64; 2]> = (0..c.b_levels.len())
                    .filter_map(|ib| to(c.cell(ia, ib)))
                    .collect();
                if pts.len() > 1 {
                    let last = pts[pts.len() - 1];
                    pu.line(
                        Line::new("", PlotPoints::from(pts))
                            .color(theme::series_color(0))
                            .width(1.8_f32),
                    );
                    pu.text(
                        Text::new(
                            "",
                            PlotPoint::new(last[0], last[1]),
                            RichText::new(fmt_param(da, u, c.a_levels[ia])).small(),
                        )
                        .color(theme::series_color(0))
                        .anchor(Align2::LEFT_BOTTOM),
                    );
                }
            }
            for ib in 0..c.b_levels.len() {
                let pts: Vec<[f64; 2]> = (0..c.a_levels.len())
                    .filter_map(|ia| to(c.cell(ia, ib)))
                    .collect();
                if pts.len() > 1 {
                    let last = pts[pts.len() - 1];
                    pu.line(
                        Line::new("", PlotPoints::from(pts))
                            .color(theme::series_color(1))
                            .width(1.8_f32),
                    );
                    pu.text(
                        Text::new(
                            "",
                            PlotPoint::new(last[0], last[1]),
                            RichText::new(fmt_param(db, u, c.b_levels[ib])).small(),
                        )
                        .color(theme::series_color(1))
                        .anchor(Align2::RIGHT_TOP),
                    );
                }
            }
            let (mut ok_pts, mut bad_pts) = (Vec::new(), Vec::new());
            for cell in &c.cells {
                if let Some(p) = to(cell) {
                    if cell.feasible {
                        ok_pts.push(p);
                    } else {
                        bad_pts.push(p);
                    }
                }
            }
            pu.points(
                Points::new("", PlotPoints::from(ok_pts))
                    .color(pal.text)
                    .radius(2.5_f32),
            );
            pu.points(
                Points::new("", PlotPoints::from(bad_pts))
                    .shape(MarkerShape::Cross)
                    .color(pal.bad)
                    .radius(5.0_f32),
            );
            if let Some(p) = c.optimum.and_then(|i| to(&c.cells[i])) {
                pu.points(
                    Points::new("", PlotPoints::from(vec![p]))
                        .shape(MarkerShape::Diamond)
                        .color(pal.good)
                        .radius(8.0_f32),
                );
            }
            if let Some(p) = state.hover_cell.and_then(|i| to(&c.cells[i])) {
                pu.points(
                    Points::new("", PlotPoints::from(vec![p]))
                        .shape(MarkerShape::Circle)
                        .filled(false)
                        .color(pal.accent)
                        .radius(9.0_f32),
                );
            }
            if let Some(pos) = pu.pointer_coordinate() {
                let b = pu.plot_bounds();
                let (sx, sy) = (
                    (b.max()[0] - b.min()[0]).max(1e-12),
                    (b.max()[1] - b.min()[1]).max(1e-12),
                );
                hover = c
                    .cells
                    .iter()
                    .enumerate()
                    .filter_map(|(i, cell)| {
                        to(cell).map(|p| {
                            (
                                i,
                                ((p[0] - pos.x) / sx).powi(2) + ((p[1] - pos.y) / sy).powi(2),
                            )
                        })
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .filter(|(_, d)| *d < 0.004)
                    .map(|(i, _)| i);
            }
        });
    state.hover_cell = if plot.response.hovered() { hover } else { None };
    if let Some(i) = state.hover_cell {
        let cell = &c.cells[i];
        plot.response.on_hover_ui_at_pointer(|ui| {
            ui.set_max_width(340.0);
            ui.label(
                RichText::new(format!(
                    "{} = {}",
                    label_of(&a.id),
                    fmt_param(da, u, cell.a)
                ))
                .strong(),
            );
            ui.label(
                RichText::new(format!(
                    "{} = {}",
                    label_of(&b.id),
                    fmt_param(db, u, cell.b)
                ))
                .strong(),
            );
            match &cell.outputs {
                Some(o) => {
                    for out in [
                        Out::W0,
                        Out::Fuel,
                        Out::Empty,
                        Out::WingArea,
                        Out::WingLoading,
                        Out::Loading,
                        Out::Cost,
                    ] {
                        ui.label(format!(
                            "{}: {}",
                            out.label(),
                            fmt_out(out, u, prop, o.get(out))
                        ));
                    }
                }
                None => {
                    ui.label("no design");
                }
            }
            if cell.feasible {
                ui.colored_label(pal.good, "feasible");
            } else {
                ui.colored_label(pal.bad, format!("infeasible: {}", cell.violated.join("; ")));
            }
        });
    }
    ui.horizontal(|ui| {
        ui.checkbox(&mut state.show_table, "Cell table");
        let (csv, json) = (
            c.to_csv(),
            serde_json::to_string_pretty(&*c).unwrap_or_default(),
        );
        if ui.button("Export CSV").clicked() {
            export(state, "carpet.csv", csv);
        }
        if ui.button("Export JSON").clicked() {
            export(state, "carpet.json", json);
        }
    });
    if state.show_table {
        let obj = c.spec.objective;
        egui::ScrollArea::both().max_height(130.0).show(ui, |ui| {
            egui::Grid::new("carpet_table")
                .spacing([14.0, 3.0])
                .striped(true)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{} \\ {}", label_of(&a.id), label_of(&b.id)))
                            .small()
                            .weak(),
                    );
                    for &vb in &c.b_levels {
                        ui.label(RichText::new(fmt_param(db, u, vb)).small().strong());
                    }
                    ui.end_row();
                    for (ia, &va) in c.a_levels.iter().enumerate() {
                        ui.label(RichText::new(fmt_param(da, u, va)).small().strong());
                        for ib in 0..c.b_levels.len() {
                            let cell = c.cell(ia, ib);
                            let txt = cell.outputs.as_ref().map_or("–".to_string(), |o| {
                                theme::fmt_num(disp(obj, u, prop, o.get(obj)))
                            });
                            let is_opt = c.optimum == Some(ia * c.b_levels.len() + ib);
                            let col = if is_opt {
                                pal.good
                            } else if cell.feasible {
                                pal.text
                            } else {
                                pal.bad
                            };
                            let mut t = RichText::new(txt).color(col);
                            if is_opt {
                                t = t.strong();
                            }
                            ui.label(t);
                        }
                        ui.end_row();
                    }
                });
        });
    }
}

fn swatch(ui: &mut egui::Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    ui.painter().rect_filled(r, 3.0, c);
}

// ---------------------------------------------------------------------------------------------
// Growth factors and the weight-driver ranking.
// ---------------------------------------------------------------------------------------------

fn growth_view(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx, pkey: &str) {
    let u = ctx.units;
    let pal = theme::pal(ui.ctx());
    let sig = sig_of(&[pkey.into()]);
    let stale = state.growth.stale(sig);
    if stale && !state.growth.running && (state.live || state.growth.done.is_none()) {
        let p = ctx.project.clone();
        state.growth.spawn(ui.ctx().clone(), sig, move |_| {
            growth(&p, None).map_err(|e| e.to_string())
        });
    }
    if let Some(e) = state.growth.error() {
        ui.colored_label(pal.bad, e);
        return;
    }
    let Some(g) = state.growth.value() else {
        ui.label("Computing the growth factors.");
        return;
    };
    let (w0v, w0u) = u.show(Dim::Mass, g.w0);
    ui.label(
        RichText::new(format!(
            "At the design point (W/S {}, loading {:.3}) the aircraft weighs {} {}. Each card is the change of takeoff weight for a step in one driver, mission and design point held.",
            u.fmt(Dim::WingLoading, g.ws),
            g.loading,
            theme::fmt_num(w0v),
            w0u
        ))
        .small(),
    );
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(4.0);
        let w = ui.available_width();
        let cols = ((w / 250.0) as usize).clamp(1, 4);
        let cw = (w - (cols as f32 - 1.0) * 10.0) / cols as f32 - 2.0;
        egui::Grid::new("growth_cards").spacing([10.0, 10.0]).show(ui, |ui| {
            for (n, f) in g.factors.iter().enumerate() {
                growth_card(ui, f, &g, u, cw);
                if (n + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });
        ui.add_space(10.0);
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.horizontal(|ui| {
                theme::card_title(ui, "What drives my weight");
                crate::help::tip(ui, "trades.drivers");
            });
            ui.label(RichText::new("Percent change of takeoff weight for 1 percent change of each driver (elasticity), largest first.").small().weak());
            let max = g.factors.iter().map(|f| f.elasticity.abs()).fold(0.05_f64, f64::max);
            for (rank, &i) in g.ranking.iter().enumerate() {
                let f = &g.factors[i];
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                let lw = 190.0;
                ui.painter().text(rect.left_center() + vec2(2.0, 0.0), Align2::LEFT_CENTER, format!("{}. {}", rank + 1, f.label), FontId::proportional(12.5), pal.text);
                let bw = (rect.width() - lw - 250.0).max(60.0);
                let len = (f.elasticity.abs() / max) as f32 * bw;
                let col = if f.elasticity >= 0.0 { theme::series_color(1) } else { theme::series_color(0) };
                let bar = egui::Rect::from_min_size(egui::pos2(rect.min.x + lw, rect.center().y - 6.0), vec2(len.max(1.0), 12.0));
                ui.painter().rect_filled(bar, 3.0, col);
                ui.painter().text(
                    egui::pos2(rect.min.x + lw + bw + 8.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    format!("ε {:+.2}   10 % gives {:+.1} %", f.elasticity, f.elasticity * 10.0),
                    FontId::monospace(11.5),
                    pal.dim,
                );
                resp.on_hover_text(format!("{}\n{}", f.symbol, f.source));
            }
            ui.horizontal(|ui| {
                swatch(ui, theme::series_color(1));
                ui.label(RichText::new("more of it raises weight").small().weak());
                swatch(ui, theme::series_color(0));
                ui.label(RichText::new("more of it lowers weight").small().weak());
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (csv, json) = (growth_csv(&g), serde_json::to_string_pretty(&*g).unwrap_or_default());
            if ui.button("Export CSV").clicked() {
                export(state, "growth.csv", csv);
            }
            if ui.button("Export JSON").clicked() {
                export(state, "growth.json", json);
            }
        });
    });
}

fn growth_csv(g: &Growth) -> String {
    let mut s = String::from("rank,driver,per,change_of_w0_kg,elasticity,closed_form_kg\n");
    for (r, &i) in g.ranking.iter().enumerate() {
        let f = &g.factors[i];
        s += &format!(
            "{},{},\"{}\",{},{},{}\n",
            r + 1,
            f.label,
            f.per_label,
            f.d_w0,
            f.elasticity,
            f.closed_form.map(|v| v.to_string()).unwrap_or_default()
        );
    }
    s
}

fn growth_card(ui: &mut egui::Ui, f: &acd_trades::GrowthFactor, g: &Growth, u: UnitSystem, w: f32) {
    let pal = theme::pal(ui.ctx());
    let ratio = matches!(f.driver, Driver::Payload | Driver::EmptyWeight);
    // Range steps follow the unit system (100 km or 100 nmi); the change is linear in the step.
    let (d_w0, per) = match (f.driver, u) {
        (Driver::Range, UnitSystem::Imperial) => {
            (f.d_w0 * 185_200.0 / f.per, "100 nmi of range".to_string())
        }
        _ => (f.d_w0, f.per_label.to_string()),
    };
    let resp =
        theme::card_frame(ui.ctx())
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(w - 26.0);
                    ui.set_min_height(104.0);
                    theme::card_title(ui, f.label);
                    let big = if ratio {
                        format!("{:.2}", d_w0)
                    } else {
                        let (v, unit) = u.show(Dim::Mass, d_w0);
                        format!("{v:+.1} {unit}")
                    };
                    ui.label(RichText::new(big).size(24.0).strong().color(
                        if f.elasticity >= 0.0 {
                            pal.text
                        } else {
                            pal.good
                        },
                    ));
                    let sub = if ratio {
                        format!("kg of takeoff weight per kg ({})", f.symbol)
                    } else {
                        format!("takeoff weight per {per}")
                    };
                    ui.label(RichText::new(sub).small().weak());
                    ui.label(
                        RichText::new(format!(
                            "ε {:+.2}: +10 % gives {:+.1} % weight",
                            f.elasticity,
                            10.0 * f.elasticity
                        ))
                        .small(),
                    );
                });
            })
            .response;
    let _ = g;
    resp.on_hover_ui_at_pointer(|ui| {
        ui.set_max_width(340.0);
        ui.label(RichText::new(format!("{}  ({})", f.label, f.symbol)).strong());
        ui.label(format!("per {}", f.per_label));
        if let Some(c) = f.closed_form {
            let ok = (c - f.d_w0).abs() <= 1e-4 * c.abs().max(1e-12);
            ui.label(
                RichText::new(format!(
                    "closed form {} {}",
                    if ratio {
                        format!("{c:.3}")
                    } else {
                        format!("{c:+.2} kg")
                    },
                    if ok { "matches" } else { "differs" }
                ))
                .small(),
            );
        }
        ui.label(RichText::new(f.source).small().weak());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_round_trip_json() {
        let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        for n in BUILTIN {
            let pre = builtin(n, &p).unwrap_or_else(|| panic!("{n}"));
            let back = preset_from_json(&preset_to_json(&pre)).unwrap();
            assert_eq!(
                (back.a, back.b, back.x, back.y),
                (pre.a, pre.b, pre.x, pre.y)
            );
        }
    }

    #[test]
    fn builtin_axes_exist_in_the_project() {
        let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let ids: Vec<String> = pick_items(&p).into_iter().map(|i| i.id).collect();
        for n in BUILTIN {
            let pre = builtin(n, &p).unwrap();
            for id in [&pre.a.id, &pre.b.id] {
                assert!(
                    ids.contains(id) || id.starts_with("aero.ld") || id.starts_with("mission.sfc"),
                    "{id}"
                );
            }
        }
    }

    #[test]
    fn nice_ceil_steps() {
        assert_eq!(nice_ceil(3.2), 5.0);
        assert_eq!(nice_ceil(12.0), 20.0);
    }
}
