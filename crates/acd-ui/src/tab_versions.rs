//! Versions tab: snapshots of the design, a timeline with branches, side-by-side comparison of
//! any two versions (or a version against the working copy) with overlaid constraint diagrams,
//! a grouped field diff, a result-delta table and an attribution waterfall ("what caused this").
//!
//! The store, diff and attribution engines live in the `acd-versions` crate; this file only draws
//! them. Comparisons and attribution run on a background thread so the tab never blocks.

use crate::theme;
use acd_core::units::{Dim, UnitSystem};
use acd_core::{solve, Project, Solution};
use acd_versions::attribution::{Attribution, MetricAttribution};
use acd_versions::baseline::GATES;
use acd_versions::diff::{group_title, Change, ChangeKind, ConstraintStatus};
use acd_versions::result::{
    format_delta, format_metric, Better, MarginDelta, MetricDelta, Presence,
};
use acd_versions::store::{store_dir, LineageRow, Snapshot, Store};
use acd_versions::time::{ago, now_unix};
use acd_versions::{compare, summarize, AutoReason, Comparison};
use eframe::egui::{
    self, vec2, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind,
};
use egui_plot::{Legend, Line, LineStyle, PlotPoints, Points};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

const ROW_H: f32 = 58.0;
const LEFT_W: f32 = 330.0;

/// What the tab asks the app to do.
pub enum Action {
    /// Replace the working project (already confirmed by the user).
    Restore {
        project: Box<Project>,
        label: String,
    },
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Sel {
    Current,
    Snap(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Summary,
    Diagram,
    Inputs,
    Causes,
    History,
}

struct Loaded {
    cmp: Comparison,
    sol_a: Solution,
    sol_b: Solution,
    since: f64,
}

enum Msg {
    Compared(u64, Box<Loaded>),
    Progress(u64, usize, usize),
    Attributed(u64, Box<Attribution>),
}

#[derive(Default)]
struct Editing {
    id: String,
    name: String,
    note: String,
    tag: String,
}

pub struct State {
    dir: Option<PathBuf>,
    snaps: Vec<Snapshot>,
    head: Option<String>,
    rows: Vec<LineageRow>,
    name: String,
    note: String,
    /// Index into [`GATES`] for the next baseline.
    gate: usize,
    history: Vec<crate::versions_history::Row>,
    a: Option<Sel>,
    b: Sel,
    selected: Option<String>,
    view: View,
    show_auto: bool,
    filter: String,
    gen: Arc<AtomicU64>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    key: Option<(Sel, Sel, u64)>,
    loading: bool,
    loaded: Option<Loaded>,
    attr: Option<Attribution>,
    attr_since: f64,
    progress: Option<(usize, usize)>,
    attr_metric: String,
    confirm_restore: Option<String>,
    confirm_delete: Option<String>,
    edit: Option<Editing>,
    flash: Option<(String, f64)>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = channel();
        State {
            dir: None,
            snaps: Vec::new(),
            head: None,
            rows: Vec::new(),
            name: String::new(),
            note: String::new(),
            gate: 0,
            history: Vec::new(),
            a: None,
            b: Sel::Current,
            selected: None,
            view: match std::env::var("ACD_UI_VERSIONS_VIEW").as_deref() {
                Ok("diagram") => View::Diagram,
                Ok("inputs") => View::Inputs,
                Ok("causes") => View::Causes,
                Ok("history") => View::History,
                _ => View::Summary,
            },
            show_auto: true,
            filter: String::new(),
            gen: Arc::new(AtomicU64::new(0)),
            tx,
            rx,
            key: None,
            loading: false,
            loaded: None,
            attr: None,
            attr_since: 0.0,
            progress: None,
            attr_metric: "objective".into(),
            confirm_restore: None,
            confirm_delete: None,
            edit: None,
            flash: None,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Store access and hooks used by the app.
// ---------------------------------------------------------------------------------------------

/// Directory of the snapshot store: next to the project file, or the user's config folder for a
/// project that has not been saved yet.
pub(crate) fn dir_for(path: &str) -> PathBuf {
    if !path.trim().is_empty() {
        return store_dir(std::path::Path::new(path.trim()));
    }
    theme::config_dir_from(
        std::env::var("APPDATA").ok().as_deref(),
        std::env::var("XDG_CONFIG_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    )
    // `std::env::temp_dir` panics in the browser build, which has no filesystem; there the store
    // lives in the browser's localStorage (see `acd_versions::vfs`) under this virtual folder.
    .unwrap_or_else(|| {
        if crate::plat::WEB {
            PathBuf::from("/avides")
        } else {
            std::env::temp_dir()
        }
    })
    .join("unsaved.acd-snapshots")
}

fn project_text(p: &Project, units: UnitSystem) -> String {
    let mut q = p.clone();
    q.units = units;
    toml::to_string_pretty(&q).unwrap_or_default()
}

fn fingerprint(p: &Project) -> u64 {
    crate::sig::project_hash(p)
}

/// True when the quick-snapshot shortcut (Ctrl or Cmd + Shift + S) was pressed this frame.
pub fn shortcut_pressed(ctx: &egui::Context) -> bool {
    ctx.input_mut(|i| {
        i.consume_key(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::S,
        )
    })
}

impl State {
    /// Re-read the version folder on the next frame (after versions arrived with a project file).
    pub fn refresh(&mut self) {
        self.dir = None;
    }

    fn reload(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        let st = Store::open(dir);
        self.snaps = st.list().unwrap_or_default();
        self.head = st.head();
        self.rows = st.lineage().unwrap_or_default();
        self.history = crate::versions_history::rows(&self.snaps);
        self.key = None;
        if let Some(Sel::Snap(id)) = &self.a {
            if !self.snaps.iter().any(|s| &s.id == id) {
                self.a = None;
            }
        }
        if let Sel::Snap(id) = &self.b {
            if !self.snaps.iter().any(|s| &s.id == id) {
                self.b = Sel::Current;
            }
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|id| !self.snaps.iter().any(|s| &s.id == id))
        {
            self.selected = None;
        }
    }

    fn store(&self) -> Option<Store> {
        self.dir.clone().map(Store::open)
    }

    fn say(&mut self, now: f64, m: impl Into<String>) {
        self.flash = Some((m.into(), now));
    }

    /// Take a snapshot without opening the tab (the global shortcut). Returns a status line.
    pub fn quick_snapshot(&mut self, project: &Project, units: UnitSystem, path: &str) -> String {
        self.dir = Some(dir_for(path));
        let st = Store::open(self.dir.clone().unwrap());
        let text = project_text(project, units);
        let msg = match st.save(&text, None, "quick snapshot") {
            Ok(s) => format!("Snapshot \"{}\" saved ({})", s.name, s.id),
            Err(e) => format!("Could not save snapshot: {e}"),
        };
        self.reload();
        msg
    }

    /// Automatic snapshot before a bulk edit (CFD polar applied, optimizer result applied,
    /// requirements set imported). Does nothing when the project equals the last snapshot.
    pub fn auto_snapshot(
        &mut self,
        project: &Project,
        units: UnitSystem,
        path: &str,
        reason: AutoReason,
    ) {
        self.dir = Some(dir_for(path));
        let st = Store::open(self.dir.clone().unwrap());
        let _ = st.auto_snapshot(&project_text(project, units), reason);
        self.reload();
    }

    fn save_baseline(&mut self, project: &Project, units: UnitSystem, now: f64) {
        let Some(st) = self.store() else { return };
        let gate = GATES[self.gate.min(GATES.len() - 1)];
        // An unnamed baseline takes the gate's name, numbered when that is taken.
        let mut name = self.name.trim().to_string();
        if name.is_empty() {
            name = gate.to_string();
            let mut n = 2;
            while self
                .snaps
                .iter()
                .any(|s| s.name.eq_ignore_ascii_case(&name))
            {
                name = format!("{gate} {n}");
                n += 1;
            }
        }
        match st.baseline(&project_text(project, units), &name, gate, self.note.trim()) {
            Ok(s) => {
                self.name.clear();
                self.note.clear();
                self.say(now, format!("Baseline \"{}\" saved and locked", s.name));
                self.reload();
                self.selected = Some(s.id.clone());
                (self.a, self.b) = after_save(s.parent, s.id);
            }
            Err(e) => self.say(now, format!("Could not save: {e}")),
        }
    }

    fn save_current(&mut self, project: &Project, units: UnitSystem, now: f64) {
        let Some(st) = self.store() else { return };
        let name = self.name.trim().to_string();
        let name = (!name.is_empty()).then_some(name);
        match st.save(
            &project_text(project, units),
            name.as_deref(),
            self.note.trim(),
        ) {
            Ok(s) => {
                self.name.clear();
                self.note.clear();
                self.say(now, format!("Saved \"{}\"", s.name));
                self.reload();
                (self.a, self.b) = after_save(s.parent, s.id);
            }
            Err(e) => self.say(now, format!("Could not save: {e}")),
        }
    }
}

/// What to compare after saving snapshot `id`: it against the one it came from, or, for the
/// first one, against the working copy (comparing it with itself would show nothing).
fn after_save(parent: Option<String>, id: String) -> (Option<Sel>, Sel) {
    match parent {
        Some(p) => (Some(Sel::Snap(p)), Sel::Snap(id)),
        None => (Some(Sel::Snap(id)), Sel::Current),
    }
}

// ---------------------------------------------------------------------------------------------
// Comparison job.
// ---------------------------------------------------------------------------------------------

fn resolve(
    sel: &Sel,
    cur: &Project,
    snaps: &[Snapshot],
) -> Option<(String, Project, Option<acd_versions::ResultSummary>)> {
    match sel {
        Sel::Current => Some(("Working copy".into(), cur.clone(), None)),
        Sel::Snap(id) => {
            let s = snaps.iter().find(|s| &s.id == id)?;
            Some((s.name.clone(), s.project().ok()?, s.summary.clone()))
        }
    }
}

fn start_job(state: &mut State, cur: &Project, ctx: &egui::Context) {
    let a_sel = state.a.clone().unwrap_or(Sel::Current);
    let (Some(a), Some(b)) = (
        resolve(&a_sel, cur, &state.snaps),
        resolve(&state.b, cur, &state.snaps),
    ) else {
        return;
    };
    let gen = state.gen.fetch_add(1, Ordering::SeqCst) + 1;
    state.loading = true;
    state.attr = None;
    state.progress = None;
    let (tx, g, c) = (state.tx.clone(), state.gen.clone(), ctx.clone());
    crate::plat::spawn("job", move || {
        let send = |m: Msg| {
            let _ = tx.send(m);
            c.request_repaint();
        };
        let (la, pa, sa) = a;
        let (lb, pb, sb) = b;
        let sum_a = sa.unwrap_or_else(|| summarize(&pa));
        let sum_b = sb.unwrap_or_else(|| summarize(&pb));
        let cmp = compare(&la, &pa, &sum_a, &lb, &pb, &sum_b);
        let (sol_a, sol_b) = (solve(&pa), solve(&pb));
        if g.load(Ordering::SeqCst) != gen {
            return;
        }
        send(Msg::Compared(
            gen,
            Box::new(Loaded {
                cmp,
                sol_a,
                sol_b,
                since: 0.0,
            }),
        ));
        let at = acd_versions::attribute_with(&pa, &pb, &sum_a, &sum_b, &mut |d, t| {
            let _ = tx.send(Msg::Progress(gen, d, t));
            c.request_repaint();
            g.load(Ordering::SeqCst) == gen
        });
        if let Some(a) = at {
            send(Msg::Attributed(gen, Box::new(a)));
        }
    });
}

fn pump(state: &mut State, now: f64) {
    let cur = state.gen.load(Ordering::SeqCst);
    while let Ok(m) = state.rx.try_recv() {
        match m {
            Msg::Compared(g, mut l) if g == cur => {
                l.since = now;
                state.loaded = Some(*l);
                state.loading = false;
            }
            Msg::Progress(g, d, t) if g == cur => state.progress = Some((d, t)),
            Msg::Attributed(g, a) if g == cur => {
                state.attr = Some(*a);
                state.attr_since = now;
                state.progress = None;
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Pure helpers (unit-tested).
// ---------------------------------------------------------------------------------------------

/// Bar length in [0, 1] for a percentage change (saturates at +-50 %).
fn bar_fraction(pct: f64) -> f32 {
    (pct.abs() / 50.0).clamp(0.0, 1.0) as f32
}

/// Start and end of each waterfall bar, running from `a` through the contributions and the
/// interaction residual.
fn waterfall(a: f64, parts: &[f64], residual: f64) -> Vec<(f64, f64)> {
    let mut cur = a;
    parts
        .iter()
        .chain(std::iter::once(&residual))
        .map(|d| {
            let s = cur;
            cur += d;
            (s, cur)
        })
        .collect()
}

fn lane_x(left: f32, lane: usize) -> f32 {
    left + 10.0 + lane as f32 * 13.0
}

fn good_bad(p: &theme::Pal, m: &MetricDelta) -> Color32 {
    match m.improved() {
        Some(true) => p.good,
        Some(false) => p.bad,
        None => p.accent,
    }
}

fn sel_label(sel: &Sel, snaps: &[Snapshot]) -> String {
    match sel {
        Sel::Current => "Working copy".into(),
        Sel::Snap(id) => snaps
            .iter()
            .find(|s| &s.id == id)
            .map_or(id.clone(), |s| s.name.clone()),
    }
}

// ---------------------------------------------------------------------------------------------
// The tab.
// ---------------------------------------------------------------------------------------------

pub fn show(
    state: &mut State,
    ui: &mut egui::Ui,
    project: &Project,
    solution: Option<&Solution>,
    units: UnitSystem,
    path: &str,
) -> Option<Action> {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let dir = dir_for(path);
    if state.dir.as_ref() != Some(&dir) {
        state.dir = Some(dir);
        state.a = None;
        state.b = Sel::Current;
        state.selected = None;
        state.loaded = None;
        state.reload();
    }
    pump(state, now);

    // Default comparison: the newest snapshot against the working copy.
    if state.a.is_none() {
        state.a = state
            .head
            .clone()
            .or_else(|| state.snaps.last().map(|s| s.id.clone()))
            .map(Sel::Snap);
    }
    let fp = fingerprint(project);
    let involves_current = state.a == Some(Sel::Current) || state.b == Sel::Current;
    if let Some(a) = state.a.clone() {
        if a == state.b {
            state.loaded = None;
        } else {
            let key = (a, state.b.clone(), if involves_current { fp } else { 0 });
            if state.key.as_ref() != Some(&key) {
                state.key = Some(key);
                start_job(state, project, &ctx);
            }
        }
    }

    let mut action = None;
    let total_h = ui.available_height();
    // On a narrow pane (iPad portrait, a split window) stack the timeline above the comparison; side by
    // side the comparison was squeezed and ran past the right edge.
    let down = egui::Layout::top_down(egui::Align::Min);
    if ui.available_width() < 900.0 {
        let w = ui.available_width();
        ui.allocate_ui_with_layout(vec2(w, total_h * 0.4), down, |ui| {
            action = timeline(state, ui, project, solution, units, now);
        });
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(vec2(w, ui.available_height()), down, |ui| {
            if let Some(a) = comparison(state, ui, solution, units, now) {
                action = Some(a);
            }
        });
    } else {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(LEFT_W, total_h), down, |ui| {
                action = timeline(state, ui, project, solution, units, now);
            });
            ui.add_space(8.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), total_h), down, |ui| {
                if let Some(a) = comparison(state, ui, solution, units, now) {
                    action = Some(a);
                }
            });
        });
    }
    if let Some(a) = dialogs(state, &ctx, project, units, now) {
        action = Some(a);
    }
    if let Some((_, t0)) = &state.flash {
        if now - t0 > 4.0 {
            state.flash = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
    action
}

// ---- left column ----

fn chip(
    ui: &mut egui::Ui,
    rect: Rect,
    text: &str,
    on: bool,
    col: Color32,
    p: &theme::Pal,
) -> egui::Response {
    let r = ui.interact(
        rect,
        Id::new(("chip", rect.min.x as i32, rect.min.y as i32, text)),
        Sense::click(),
    );
    let a = ui.ctx().animate_bool_with_time(r.id, on, 0.12);
    let h = ui
        .ctx()
        .animate_bool_with_time(r.id.with("h"), r.hovered(), 0.12);
    let fill = col.gamma_multiply(0.18 * a + 0.1 * h);
    ui.painter().rect(
        rect,
        CornerRadius::same(5),
        fill,
        Stroke::new(1.0_f32, if on { col } else { p.border }),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(11.0),
        if on { col } else { p.dim },
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn headline(s: &Snapshot, units: UnitSystem) -> String {
    match s.summary.as_ref().and_then(|m| m.objective.map(|o| (m, o))) {
        Some((m, o)) => format!(
            "{} {}",
            m.objective_label,
            format_metric(acd_versions::result::MetricKind::Mass, o, units, false)
        ),
        None => "infeasible".into(),
    }
}

fn timeline(
    state: &mut State,
    ui: &mut egui::Ui,
    project: &Project,
    solution: Option<&Solution>,
    units: UnitSystem,
    now: f64,
) -> Option<Action> {
    let p = theme::pal(ui.ctx());
    let mut action = None;
    let h = ui.available_height();
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_min_height(h - 26.0);
        ui.set_width(ui.available_width() - 26.0);
        theme::card_title(ui, "Save a version");
        ui.add(egui::TextEdit::singleline(&mut state.name).hint_text("Name (optional)").desired_width(f32::INFINITY));
        ui.add(egui::TextEdit::singleline(&mut state.note).hint_text("Note: why this version matters").desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            if ui.button(RichText::new("Save snapshot").strong()).clicked() {
                state.save_current(project, units, now);
            }
            ui.label(RichText::new("Ctrl+Shift+S saves a quick one anywhere").small().weak());
            crate::help::tip(ui, "versions.overview");
        });
        ui.horizontal_wrapped(|ui| {
            crate::controls::segmented(ui, &mut state.gate, &GATES);
            if ui
                .button("Save baseline")
                .on_hover_text("A named snapshot for a review gate. It cannot be changed or deleted.")
                .clicked()
            {
                state.save_baseline(project, units, now);
            }
        });
        if let Some((m, t0)) = &state.flash {
            let k = (1.0 - ((now - t0) / 4.0)).clamp(0.0, 1.0) as f32;
            ui.label(RichText::new(m).small().color(p.good.gamma_multiply(0.4 + 0.6 * k)));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            theme::card_title(ui, "Timeline");
            ui.checkbox(&mut state.show_auto, RichText::new("automatic").small());
        });
        ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text("Filter by name, note or tag").desired_width(f32::INFINITY));
        ui.add_space(4.0);

        let q = state.filter.to_lowercase();
        let (rows, snaps) = (state.rows.clone(), state.snaps.clone());
        let visible: Vec<&LineageRow> = rows
            .iter()
            .filter(|r| {
                let s = &snaps[r.index];
                (state.show_auto || !s.is_auto() || r.is_head)
                    && (q.is_empty()
                        || s.name.to_lowercase().contains(&q)
                        || s.note.to_lowercase().contains(&q)
                        || s.tags.iter().any(|t| t.to_lowercase().contains(&q)))
            })
            .collect();
        let lanes = rows.iter().map(|r| r.lane).max().unwrap_or(0) + 1;
        let graph_w = 10.0 + lanes as f32 * 13.0 + 6.0;
        let list_h = (ui.available_height() - 150.0).max(120.0);
        egui::ScrollArea::vertical()
            .id_salt("versions_timeline")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let w = ui.available_width();
                // Working copy pseudo-row.
                let (rect, _) = ui.allocate_exact_size(vec2(w, ROW_H - 10.0), Sense::hover());
                let cur_obj = solution.and_then(|s| s.design.as_ref().map(|d| d.objective));
                let dirty = state
                    .head
                    .as_ref()
                    .and_then(|h| snaps.iter().find(|s| &s.id == h))
                    .is_none_or(|s| !acd_versions::store::same_project(&s.toml, &project_text(project, units)));
                row_current(ui, rect, state, cur_obj, dirty, units, graph_w, &p);
                if visible.is_empty() {
                    ui.add_space(10.0);
                    ui.label(RichText::new("No versions yet. Save one to start a history you can compare and restore.").weak());
                }
                let n = visible.len();
                if n > 0 {
                    let (rect, _) = ui.allocate_exact_size(vec2(w, ROW_H * n as f32), Sense::hover());
                    let pos = |i: usize| rect.top() + ROW_H * i as f32 + ROW_H * 0.5;
                    // Connections first, so dots sit on top.
                    for (i, r) in visible.iter().enumerate() {
                        let Some(pi) = r.parent_lane.and(visible.iter().position(|x| Some(&x.id) == snaps[r.index].parent.as_ref())) else {
                            continue;
                        };
                        let (c, pr) = (r, visible[pi]);
                        let (xc, xp) = (lane_x(rect.left(), c.lane), lane_x(rect.left(), pr.lane));
                        let col = theme::series_color(c.lane).gamma_multiply(0.8);
                        let pts = if xc == xp {
                            vec![Pos2::new(xc, pos(i)), Pos2::new(xp, pos(pi))]
                        } else {
                            vec![Pos2::new(xc, pos(i)), Pos2::new(xc, pos(pi) - ROW_H * 0.3), Pos2::new(xp, pos(pi))]
                        };
                        ui.painter().add(egui::Shape::line(pts, Stroke::new(2.0_f32, col)));
                    }
                    for (i, r) in visible.iter().enumerate() {
                        let s = &snaps[r.index];
                        let row = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + ROW_H * i as f32), vec2(w, ROW_H - 4.0));
                        let resp = ui.interact(row, Id::new(("vrow", &s.id)), Sense::click());
                        let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
                        let is_sel = state.selected.as_ref() == Some(&s.id);
                        ui.painter().rect(
                            row,
                            CornerRadius::same(6),
                            p.card_hover.gamma_multiply(0.6 * hover + if is_sel { 0.7 } else { 0.0 }),
                            Stroke::new(1.0_f32, if is_sel { p.accent } else { Color32::TRANSPARENT }),
                            StrokeKind::Inside,
                        );
                        let dot = Pos2::new(lane_x(rect.left(), r.lane), row.center().y);
                        let col = theme::series_color(r.lane);
                        ui.painter().circle_filled(dot, if r.is_head { 6.0 } else { 4.5 }, col);
                        if r.is_head {
                            ui.painter().circle_stroke(dot, 8.5, Stroke::new(1.5_f32, col));
                        }
                        let tx = rect.left() + graph_w + 4.0;
                        let text_clip = Rect::from_min_max(Pos2::new(tx, row.top()), Pos2::new(row.right() - 62.0, row.bottom()));
                        let pt = ui.painter().with_clip_rect(text_clip);
                        let nm = pt.text(Pos2::new(tx, row.top() + 7.0), Align2::LEFT_TOP, &s.name, FontId::proportional(13.5), p.text);
                        let mut x = nm.right() + 6.0;
                        if s.is_auto() {
                            x = badge(&pt, x, row.top() + 8.0, "auto", p.dim, &p);
                        }
                        if let Some(b) = &s.baseline {
                            x = badge(&pt, x, row.top() + 8.0, &format!("baseline {}", b.gate), p.good, &p);
                        }
                        for t in &s.tags {
                            x = badge(&pt, x, row.top() + 8.0, t, p.accent, &p);
                        }
                        let parent_obj = s.parent.as_ref().and_then(|pid| snaps.iter().find(|x| &x.id == pid)).and_then(|x| x.summary.as_ref()?.objective);
                        let delta = s.summary.as_ref().and_then(|m| m.objective).zip(parent_obj).map(|(a, b)| (a - b) / b * 100.0);
                        let sub = format!(
                            "{} · {}{}",
                            ago(now_unix(), s.created),
                            headline(s, units),
                            delta.map_or(String::new(), |d| format!("  ({d:+.1}%)"))
                        );
                        pt.text(Pos2::new(tx, row.top() + 26.0), Align2::LEFT_TOP, sub, FontId::proportional(11.5), p.dim);
                        if !s.note.is_empty() {
                            pt.text(Pos2::new(tx, row.top() + 41.0), Align2::LEFT_TOP, &s.note, FontId::proportional(11.0), p.dim.gamma_multiply(0.8));
                        }
                        // A / B chips.
                        let a_on = state.a == Some(Sel::Snap(s.id.clone()));
                        let b_on = state.b == Sel::Snap(s.id.clone());
                        let ca = Rect::from_min_size(Pos2::new(row.right() - 56.0, row.top() + 6.0), vec2(24.0, 20.0));
                        let cb = ca.translate(vec2(28.0, 0.0));
                        if chip(ui, ca, "A", a_on, p.accent, &p).on_hover_text("Compare from this version").clicked() {
                            state.a = Some(Sel::Snap(s.id.clone()));
                        }
                        if chip(ui, cb, "B", b_on, p.warn, &p).on_hover_text("Compare to this version").clicked() {
                            state.b = Sel::Snap(s.id.clone());
                        }
                        if resp.clicked() {
                            state.selected = Some(s.id.clone());
                        }
                    }
                }
            });
        ui.separator();
        if let Some(a) = detail(state, ui, now) {
            action = Some(a);
        }
    });
    action
}

fn badge(pt: &egui::Painter, x: f32, y: f32, text: &str, col: Color32, p: &theme::Pal) -> f32 {
    let g = pt.layout_no_wrap(text.to_string(), FontId::proportional(10.0), col);
    let r = Rect::from_min_size(Pos2::new(x, y - 1.0), g.size() + vec2(8.0, 3.0));
    pt.rect(
        r,
        CornerRadius::same(4),
        col.gamma_multiply(0.14),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    pt.galley(Pos2::new(x + 4.0, y), g, col);
    r.right() + 4.0
}

#[allow(clippy::too_many_arguments)]
fn row_current(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut State,
    obj: Option<f64>,
    dirty: bool,
    units: UnitSystem,
    graph_w: f32,
    p: &theme::Pal,
) {
    let r = ui.interact(rect, Id::new("vrow_current"), Sense::hover());
    let h = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.12);
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(6),
        p.card_hover.gamma_multiply(0.4 + 0.4 * h),
    );
    let dot = Pos2::new(lane_x(rect.left(), 0), rect.center().y);
    ui.painter()
        .circle_stroke(dot, 5.0, Stroke::new(2.0_f32, p.warn));
    let tx = rect.left() + graph_w + 4.0;
    let pt = ui.painter().with_clip_rect(Rect::from_min_max(
        Pos2::new(tx, rect.top()),
        Pos2::new(rect.right() - 62.0, rect.bottom()),
    ));
    pt.text(
        Pos2::new(tx, rect.top() + 6.0),
        Align2::LEFT_TOP,
        "Working copy",
        FontId::proportional(13.5),
        p.text,
    );
    let sub = match (obj, dirty) {
        (Some(o), true) => format!(
            "unsaved changes · {}",
            format_metric(acd_versions::result::MetricKind::Mass, o, units, false)
        ),
        (Some(_), false) => "matches the latest version".to_string(),
        _ => "solving...".to_string(),
    };
    pt.text(
        Pos2::new(tx, rect.top() + 24.0),
        Align2::LEFT_TOP,
        sub,
        FontId::proportional(11.5),
        if dirty { p.warn } else { p.dim },
    );
    let ca = Rect::from_min_size(
        Pos2::new(rect.right() - 56.0, rect.top() + 6.0),
        vec2(24.0, 20.0),
    );
    let cb = ca.translate(vec2(28.0, 0.0));
    if chip(ui, ca, "A", state.a == Some(Sel::Current), p.accent, p).clicked() {
        state.a = Some(Sel::Current);
    }
    if chip(ui, cb, "B", state.b == Sel::Current, p.warn, p).clicked() {
        state.b = Sel::Current;
    }
}

/// Detail and actions for the selected snapshot.
fn detail(state: &mut State, ui: &mut egui::Ui, now: f64) -> Option<Action> {
    let Some(id) = state.selected.clone() else {
        ui.label(
            RichText::new(
                "Click a version for its note, tags and actions. A and B choose what to compare.",
            )
            .small()
            .weak(),
        );
        return None;
    };
    let s = state.snaps.iter().find(|s| s.id == id)?.clone();
    let p = theme::pal(ui.ctx());
    ui.label(RichText::new(&s.name).strong());
    ui.label(
        RichText::new(format!(
            "{} · {}",
            acd_versions::time::format_utc(s.created),
            s.id
        ))
        .small()
        .weak(),
    );
    if let Some(r) = &s.auto {
        ui.label(
            RichText::new(format!("Automatic snapshot: {r}"))
                .small()
                .color(p.dim),
        );
    }
    if !s.note.is_empty() {
        ui.label(RichText::new(&s.note).small());
    }
    let locked = s.baseline.is_some();
    let refuse = |state: &mut State| {
        state.say(
            now,
            acd_versions::store::StoreError::Locked(s.name.clone()).to_string(),
        )
    };
    if let Some(b) = &s.baseline {
        let check = acd_versions::baseline::verify(&s, &state.snaps);
        ui.label(
            RichText::new(format!(
                "Locked {} baseline · sha256 {} · {}",
                b.gate,
                b.sha256.chars().take(12).collect::<String>(),
                check
                    .as_ref()
                    .map_or_else(|e| e.clone(), |()| "verified".into())
            ))
            .small()
            .color(if check.is_ok() { p.good } else { p.bad }),
        );
    }
    ui.horizontal_wrapped(|ui| {
        if ui
            .button("Restore…")
            .on_hover_text("Replace the working copy with this version")
            .clicked()
        {
            state.confirm_restore = Some(s.id.clone());
        }
        if ui
            .button("Edit")
            .on_hover_text("Rename, edit the note, tag")
            .clicked()
        {
            if locked {
                return refuse(state);
            }
            state.edit = Some(Editing {
                id: s.id.clone(),
                name: s.name.clone(),
                note: s.note.clone(),
                tag: String::new(),
            });
        }
        if ui
            .button("Re-solve")
            .on_hover_text("Solve this version again and refresh its stored result")
            .clicked()
        {
            if locked {
                return refuse(state);
            }
            if let Some(st) = state.store() {
                match st.resummarize(&s.id) {
                    Ok(_) => state.say(now, "Result refreshed"),
                    Err(e) => state.say(now, e.to_string()),
                }
                state.reload();
            }
        }
        if ui.button(RichText::new("Delete…").color(p.bad)).clicked() {
            if locked {
                return refuse(state);
            }
            state.confirm_delete = Some(s.id.clone());
        }
    });
    None
}

fn dialogs(
    state: &mut State,
    ctx: &egui::Context,
    project: &Project,
    units: UnitSystem,
    now: f64,
) -> Option<Action> {
    let mut action = None;
    if let Some(id) = state.confirm_restore.clone() {
        let name = state
            .snaps
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let mut open = true;
        egui::Window::new("Restore this version?")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(format!("The working copy is replaced by \"{name}\"."));
                ui.label(RichText::new("Your current inputs are first kept as an automatic snapshot, so nothing is lost. The project file on disk changes only when you save.").small().weak());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Restore").strong()).clicked() {
                        if let Some(st) = state.store() {
                            let _ = st.auto_snapshot(&project_text(project, units), AutoReason::Restore);
                            match st.restore(&id).and_then(|s| s.project().map(|p| (s, p))) {
                                Ok((s, p)) => {
                                    action = Some(Action::Restore { project: Box::new(p), label: s.name.clone() });
                                    state.say(now, format!("Restored \"{}\"", s.name));
                                }
                                Err(e) => state.say(now, e.to_string()),
                            }
                            state.reload();
                        }
                        state.confirm_restore = None;
                    }
                    if ui.button("Cancel").clicked() {
                        state.confirm_restore = None;
                    }
                });
            });
        if !open {
            state.confirm_restore = None;
        }
    }
    if let Some(id) = state.confirm_delete.clone() {
        let name = state
            .snaps
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let mut open = true;
        egui::Window::new("Delete this version?")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(format!("\"{name}\" is removed from the history. Versions that came from it stay connected to its parent."));
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Delete").strong()).clicked() {
                        if let Some(st) = state.store() {
                            let _ = st.delete(&id);
                            state.say(now, format!("Deleted \"{name}\""));
                            state.reload();
                        }
                        state.confirm_delete = None;
                    }
                    if ui.button("Cancel").clicked() {
                        state.confirm_delete = None;
                    }
                });
            });
        if !open {
            state.confirm_delete = None;
        }
    }
    if state.edit.is_some() {
        let mut open = true;
        let mut done = false;
        let mut cancel = false;
        let mut ed = state.edit.take().unwrap();
        egui::Window::new("Edit version")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut ed.name).desired_width(f32::INFINITY));
                ui.label("Note");
                ui.add(
                    egui::TextEdit::multiline(&mut ed.note)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                ui.label("Add a tag (a tag names one version, like a release label)");
                ui.add(egui::TextEdit::singleline(&mut ed.tag).desired_width(f32::INFINITY));
                if let Some(s) = state.snaps.iter().find(|s| s.id == ed.id) {
                    ui.horizontal_wrapped(|ui| {
                        for t in s.tags.clone() {
                            if ui
                                .small_button(format!("{t}  x"))
                                .on_hover_text("Remove tag")
                                .clicked()
                            {
                                if let Some(st) = state.store() {
                                    let _ = st.untag(&s.id, &t);
                                }
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Save").strong()).clicked() {
                        done = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        if cancel {
            open = false;
        }
        if done {
            if let Some(st) = state.store() {
                let mut err = None;
                if let Err(e) = st.rename(&ed.id, &ed.name) {
                    err = Some(e.to_string());
                }
                let _ = st.set_note(&ed.id, &ed.note);
                if !ed.tag.trim().is_empty() {
                    if let Err(e) = st.tag(&ed.id, &ed.tag) {
                        err = Some(e.to_string());
                    }
                }
                match err {
                    Some(e) => state.say(now, e),
                    None => state.say(now, "Saved changes"),
                }
                state.reload();
            }
        } else if open {
            state.edit = Some(ed);
        }
    }
    action
}

// ---- right column ----

fn comparison(
    state: &mut State,
    ui: &mut egui::Ui,
    solution: Option<&Solution>,
    units: UnitSystem,
    now: f64,
) -> Option<Action> {
    let _ = solution;
    let p = theme::pal(ui.ctx());
    let mut action = None;
    if state.snaps.is_empty() {
        empty_state(ui, &p);
        return None;
    }
    // Header card: A -> B and the headline change.
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let a_lbl = sel_label(&state.a.clone().unwrap_or(Sel::Current), &state.snaps);
            let b_lbl = sel_label(&state.b, &state.snaps);
            ui.label(RichText::new("A").strong().color(p.accent));
            ui.label(RichText::new(a_lbl).strong());
            if ui.small_button("swap").on_hover_text("Swap A and B").clicked() {
                let a = state.a.clone().unwrap_or(Sel::Current);
                state.a = Some(std::mem::replace(&mut state.b, a));
            }
            ui.label(RichText::new("B").strong().color(p.warn));
            ui.label(RichText::new(b_lbl).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::help::tip(ui, "versions.compare");
                if state.loading {
                    ui.add(egui::Spinner::new().size(14.0));
                }
            });
        });
        match &state.loaded {
            Some(l) if state.a.as_ref() != Some(&state.b) => headline_strip(ui, l, units, &p, now),
            _ if state.a.as_ref() == Some(&state.b) => {
                ui.label(RichText::new("A and B are the same version. Pick two different ones with the A and B chips.").weak());
            }
            _ => {
                ui.add_space(4.0);
                theme::skeleton(ui, vec2(ui.available_width(), 38.0));
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for (v, l) in [
            (View::Summary, "Results"),
            (View::Diagram, "Diagram overlay"),
            (View::Inputs, "Inputs changed"),
            (View::Causes, "What caused it"),
            (View::History, "Baseline history"),
        ] {
            let on = state.view == v;
            let r = ui.selectable_label(on, RichText::new(l).strong());
            if r.clicked() {
                state.view = v;
                if let Some(l) = &mut state.loaded {
                    l.since = now;
                }
            }
        }
    });
    ui.add_space(4.0);
    if state.view == View::History {
        egui::ScrollArea::vertical()
            .id_salt("vcmp_history")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                crate::versions_history::show(ui, &state.history, units, &p)
            });
        return None;
    }
    let Some(l) = &state.loaded else { return None };
    if state.a.as_ref() == Some(&state.b) {
        return None;
    }
    let k = ((now - l.since) / 0.25).clamp(0.0, 1.0);
    if k < 1.0 {
        ui.ctx().request_repaint();
    }
    let kf = theme::ease_out_cubic(k) as f32;
    let h = ui.available_height();
    egui::ScrollArea::vertical()
        .id_salt(("vcmp", state.view as u8))
        .max_height(h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_opacity(0.3 + 0.7 * kf);
            match state.view {
                View::Summary => summary_view(ui, l, units, kf, &p),
                View::Diagram => diagram_view(ui, l, units),
                View::Inputs => inputs_view(ui, l, units, &mut state.filter, &p),
                View::History => {}
                View::Causes => causes_view(
                    ui,
                    l,
                    state.attr.as_ref(),
                    state.progress,
                    &mut state.attr_metric,
                    units,
                    now - state.attr_since,
                    &p,
                ),
            }
        });
    let _ = &mut action;
    action
}

fn empty_state(ui: &mut egui::Ui, p: &theme::Pal) {
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Keep every design you try").size(20.0).strong());
            ui.add_space(6.0);
            ui.label(RichText::new("Save a snapshot, change the design, then compare the two side by side:").color(p.dim));
            ui.label(RichText::new("overlaid constraint diagrams, every input that moved, how each margin and mass changed, and which change caused what.").color(p.dim));
            ui.add_space(8.0);
            ui.label(RichText::new("Type a name on the left and press Save snapshot, or press Ctrl+Shift+S from any tab.").weak());
        });
        ui.add_space(30.0);
    });
}

fn headline_strip(ui: &mut egui::Ui, l: &Loaded, units: UnitSystem, p: &theme::Pal, now: f64) {
    let r = &l.cmp.result;
    let Some(o) = r.metric("objective") else {
        return;
    };
    ui.add_space(4.0);
    // Side by side when there is room; stacked on a narrow pane (the second block used to be squeezed
    // into a one-letter-wide column on iPad portrait).
    let wide = ui.available_width() >= 520.0;
    let first = |ui: &mut egui::Ui| match (o.pct, o.delta) {
        (Some(pct), Some(d)) => {
            let col = good_bad(p, o);
            let shown = pct * theme::ease_out_cubic(((now - l.since) / 0.5).clamp(0.0, 1.0));
            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 20.0), Sense::hover());
            theme::triangle(ui, rect.center(), pct > 0.0, 12.0, col);
            ui.label(
                RichText::new(format!("{shown:+.1}%"))
                    .size(24.0)
                    .strong()
                    .color(col),
            );
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        r.objective_label.1,
                        format_delta(o.kind, d, units, r.propeller)
                    ))
                    .strong(),
                );
                ui.label(
                    RichText::new(format!(
                        "{} to {}",
                        format_metric(o.kind, o.a.unwrap_or(0.0), units, r.propeller),
                        format_metric(o.kind, o.b.unwrap_or(0.0), units, r.propeller)
                    ))
                    .small()
                    .weak(),
                );
            });
        }
        _ => {
            let msg = match (r.feasible_a, r.feasible_b) {
                (true, false) => "B is infeasible: no design meets every constraint",
                (false, true) => "A is infeasible; B is feasible",
                (false, false) => "Both versions are infeasible",
                _ => "No result change",
            };
            ui.label(RichText::new(msg).strong().color(p.warn));
        }
    };
    let second = |ui: &mut egui::Ui| {
        let n = l.cmp.params.changes.len();
        ui.vertical(|ui| {
            ui.label(
                RichText::new(format!(
                    "{n} input{} changed",
                    if n == 1 { "" } else { "s" }
                ))
                .strong(),
            );
            let nd = r.drivers.len();
            ui.label(
                RichText::new(if nd == 0 {
                    "same driving constraint".to_string()
                } else {
                    format!("{nd} driver change{}", if nd == 1 { "" } else { "s" })
                })
                .small()
                .weak(),
            );
        });
        if let Some((a, b)) = &r.method_change {
            ui.separator();
            ui.label(
                RichText::new(format!("method {a} to {b}"))
                    .small()
                    .color(p.warn),
            );
        }
    };
    if wide {
        ui.horizontal(|ui| {
            first(ui);
            ui.separator();
            second(ui);
        });
    } else {
        ui.horizontal(first);
        ui.add_space(4.0);
        ui.horizontal(second);
    }
}

// ---- summary ----

fn summary_view(ui: &mut egui::Ui, l: &Loaded, units: UnitSystem, kf: f32, p: &theme::Pal) {
    let r = &l.cmp.result;
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, "Result changes");
            crate::help::tip(ui, "versions.results");
        });
        ui.add_space(2.0);
        let col_w = [150.0, 92.0, 92.0, 92.0, 56.0];
        let bar_w = (ui.available_width() - col_w.iter().sum::<f32>() - 10.0).max(80.0);
        ui.horizontal(|ui| {
            for (w, t) in col_w.iter().zip(["", "A", "B", "Change", "%"]) {
                let (rect, _) = ui.allocate_exact_size(vec2(*w, 16.0), Sense::hover());
                ui.painter().text(
                    Pos2::new(
                        if t.is_empty() || t == "A" && false {
                            rect.left()
                        } else {
                            rect.right()
                        },
                        rect.center().y,
                    ),
                    if t.is_empty() {
                        Align2::LEFT_CENTER
                    } else {
                        Align2::RIGHT_CENTER
                    },
                    t,
                    FontId::proportional(11.0),
                    p.dim,
                );
            }
        });
        for m in &r.metrics {
            if (m.a.is_none() && m.b.is_none()) || (m.a == Some(0.0) && m.b == Some(0.0)) {
                continue;
            }
            metric_row(ui, m, r.propeller, units, &col_w, bar_w, kf, p);
        }
    });
    let moved: Vec<&MarginDelta> = r
        .margins
        .iter()
        .filter(|m| {
            m.presence != Presence::Both
                || m.delta.is_some_and(|d| d.abs() > 5e-4)
                || m.a_active != m.b_active
        })
        .collect();
    ui.add_space(6.0);
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, "Constraint margins");
            crate::help::tip(ui, "versions.margins");
        });
        ui.label(
            RichText::new(
                "Headroom of each requirement at the design point: 0 % means it sets the design.",
            )
            .small()
            .weak(),
        );
        ui.add_space(2.0);
        let shown: Vec<&MarginDelta> = if moved.is_empty() {
            r.margins.iter().collect()
        } else {
            moved
        };
        for m in shown {
            margin_row(ui, m, kf, p);
        }
        for d in &r.drivers {
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    d.name,
                    if d.now_active {
                        "now sets the design point"
                    } else {
                        "no longer sets the design point"
                    }
                ))
                .small()
                .color(if d.now_active { p.warn } else { p.good }),
            );
        }
    });
    let comps: Vec<_> = r.components.iter().filter(|c| c.delta != 0.0).collect();
    if !comps.is_empty() {
        ui.add_space(6.0);
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::card_title(ui, "Component masses");
            let max = comps.iter().map(|c| c.delta.abs()).fold(1e-9, f64::max);
            for c in comps {
                ui.horizontal(|ui| {
                    name_cell(ui, 170.0, RichText::new(&c.name).small());
                    let (rect, _) = ui.allocate_exact_size(vec2(220.0, 14.0), Sense::hover());
                    let mid = rect.center().x;
                    let wpx = (c.delta.abs() / max) as f32 * 108.0 * kf;
                    let col = if c.delta > 0.0 { p.bad } else { p.good };
                    let bar = if c.delta > 0.0 {
                        Rect::from_min_max(
                            Pos2::new(mid, rect.top() + 2.0),
                            Pos2::new(mid + wpx, rect.bottom() - 2.0),
                        )
                    } else {
                        Rect::from_min_max(
                            Pos2::new(mid - wpx, rect.top() + 2.0),
                            Pos2::new(mid, rect.bottom() - 2.0),
                        )
                    };
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(3), col.gamma_multiply(0.85));
                    ui.painter().line_segment(
                        [Pos2::new(mid, rect.top()), Pos2::new(mid, rect.bottom())],
                        Stroke::new(1.0_f32, p.border),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{}  {}",
                            format_delta(
                                acd_versions::result::MetricKind::Mass,
                                c.delta,
                                units,
                                false
                            ),
                            c.pct.map_or(String::new(), |x| format!("({x:+.1}%)"))
                        ))
                        .small(),
                    );
                });
            }
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn metric_row(
    ui: &mut egui::Ui,
    m: &MetricDelta,
    prop: bool,
    units: UnitSystem,
    col_w: &[f32; 5],
    bar_w: f32,
    kf: f32,
    p: &theme::Pal,
) {
    let key_row = m.key == "objective";
    let h = if key_row { 24.0 } else { 20.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(4),
            p.card_hover.gamma_multiply(0.6),
        );
    }
    let mut x = rect.left();
    let font = |s: f32| FontId::proportional(s);
    let pt = ui.painter();
    let cy = rect.center().y;
    pt.text(
        Pos2::new(x + 2.0, cy),
        Align2::LEFT_CENTER,
        &m.label,
        font(if key_row { 13.0 } else { 12.0 }),
        if key_row { p.text } else { p.dim },
    );
    x += col_w[0];
    let f = |v: Option<f64>| v.map_or("–".to_string(), |v| format_metric(m.kind, v, units, prop));
    pt.text(
        Pos2::new(x + col_w[1], cy),
        Align2::RIGHT_CENTER,
        f(m.a),
        font(12.0),
        p.dim,
    );
    x += col_w[1];
    pt.text(
        Pos2::new(x + col_w[2], cy),
        Align2::RIGHT_CENTER,
        f(m.b),
        font(12.0),
        p.text,
    );
    x += col_w[2];
    let col = good_bad(p, m);
    let d = m
        .delta
        .map_or("–".to_string(), |d| format_delta(m.kind, d, units, prop));
    pt.text(
        Pos2::new(x + col_w[3], cy),
        Align2::RIGHT_CENTER,
        d,
        font(12.0),
        if m.delta.is_some_and(|d| d != 0.0) {
            col
        } else {
            p.dim
        },
    );
    x += col_w[3];
    pt.text(
        Pos2::new(x + col_w[4], cy),
        Align2::RIGHT_CENTER,
        m.pct.map_or("–".into(), |v| format!("{v:+.1}%")),
        font(12.0),
        if m.pct.is_some_and(|v| v != 0.0) {
            col
        } else {
            p.dim
        },
    );
    x += col_w[4] + 10.0;
    // Centre-zero bar.
    if let Some(pct) = m.pct {
        let mid = x + bar_w * 0.5;
        let wpx = bar_fraction(pct) * bar_w * 0.5 * kf;
        let by = Rect::from_center_size(Pos2::new(mid, cy), vec2(bar_w, 8.0));
        pt.rect_filled(by, CornerRadius::same(3), p.border.gamma_multiply(0.35));
        let bar = if pct >= 0.0 {
            Rect::from_min_max(Pos2::new(mid, by.top()), Pos2::new(mid + wpx, by.bottom()))
        } else {
            Rect::from_min_max(Pos2::new(mid - wpx, by.top()), Pos2::new(mid, by.bottom()))
        };
        pt.rect_filled(bar, CornerRadius::same(3), col.gamma_multiply(0.9));
        pt.line_segment(
            [
                Pos2::new(mid, by.top() - 2.0),
                Pos2::new(mid, by.bottom() + 2.0),
            ],
            Stroke::new(1.0_f32, p.dim.gamma_multiply(0.6)),
        );
    }
}

fn margin_row(ui: &mut egui::Ui, m: &MarginDelta, kf: f32, p: &theme::Pal) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(4),
            p.card_hover.gamma_multiply(0.6),
        );
    }
    let cy = rect.center().y;
    let name = match m.presence {
        Presence::OnlyA => format!("{} (removed)", m.name),
        Presence::OnlyB => format!("{} (new)", m.name),
        Presence::Both => m.name.clone(),
    };
    let nm_clip = ui.painter().with_clip_rect(Rect::from_min_max(
        rect.min,
        Pos2::new(rect.left() + 230.0, rect.bottom()),
    ));
    nm_clip.text(
        Pos2::new(rect.left() + 2.0, cy),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(12.0),
        if m.a_active || m.b_active {
            p.text
        } else {
            p.dim
        },
    );
    // Two bars on a 0..100 % scale: A thin grey, B coloured.
    let x0 = rect.left() + 240.0;
    let w = (rect.width() - 240.0 - 150.0).max(60.0);
    let scale = |v: f64| (v.clamp(0.0, 1.0) as f32) * w * kf;
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(x0, cy - 5.0), vec2(w, 10.0)),
        CornerRadius::same(3),
        p.border.gamma_multiply(0.3),
    );
    if let Some(a) = m.a {
        ui.painter().rect_filled(
            Rect::from_min_size(Pos2::new(x0, cy - 5.0), vec2(scale(a), 4.0)),
            CornerRadius::same(2),
            p.dim.gamma_multiply(0.8),
        );
    }
    if let Some(b) = m.b {
        let col = if b < 0.02 { p.warn } else { p.accent };
        ui.painter().rect_filled(
            Rect::from_min_size(Pos2::new(x0, cy), vec2(scale(b), 5.0)),
            CornerRadius::same(2),
            col,
        );
    }
    let txt = match (m.a, m.b, m.delta) {
        (Some(a), Some(b), Some(d)) => format!(
            "{:.0}% to {:.0}%  ({:+.1} pt)",
            a * 100.0,
            b * 100.0,
            d * 100.0
        ),
        (None, Some(b), _) => format!("{:.0}%", b * 100.0),
        (Some(a), None, _) => format!("{:.0}% to  –", a * 100.0),
        _ => "–".into(),
    };
    let col = match m.delta {
        Some(d) if d < -5e-4 => p.bad,
        Some(d) if d > 5e-4 => p.good,
        _ => p.dim,
    };
    ui.painter().text(
        Pos2::new(rect.right() - 2.0, cy),
        Align2::RIGHT_CENTER,
        txt,
        FontId::proportional(11.5),
        col,
    );
}

// ---- diagram overlay ----

fn diagram_view(ui: &mut egui::Ui, l: &Loaded, units: UnitSystem) {
    let p = theme::pal(ui.ctx());
    theme::caption(
        ui,
        "Solid lines are B, dashed lines are A. The arrow joins the two design points: where the design moved on the diagram.",
        "versions.diagram",
    );
    let (k, unit) = {
        let (_, u) = units.show(Dim::WingLoading, 1.0);
        (units.show(Dim::WingLoading, 1.0).0, u)
    };
    let sol_a = crate::tab_diagram::shown_solution(&l.sol_a, units);
    let sol_b = crate::tab_diagram::shown_solution(&l.sol_b, units);
    let names: Vec<String> = {
        let mut v: Vec<String> = l.sol_b.constraint_names.clone();
        for n in &l.sol_a.constraint_names {
            if !v.contains(n) {
                v.push(n.clone());
            }
        }
        v
    };
    let h = (ui.available_height() - 4.0).max(320.0);
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("versions_diagram")
            .height(h.min(560.0))
            .legend(Legend::default().position(egui_plot::Corner::LeftBottom))
            .x_axis_label(format!("W/S ({unit})"))
            .y_axis_label(sol_b.axis_label.clone())
            .include_y(0.0)
            .show(ui, |pu| {
                for (side, sol) in [(0, &*sol_a), (1, &*sol_b)] {
                    let tag = if side == 0 { "A" } else { "B" };
                    for (i, name) in sol.constraint_names.iter().enumerate() {
                        let pts: Vec<[f64; 2]> = sol
                            .curve
                            .iter()
                            .filter_map(|c| {
                                c.per_constraint
                                    .get(i)
                                    .copied()
                                    .flatten()
                                    .map(|v| [c.ws * k, v])
                            })
                            .collect();
                        let ci = names.iter().position(|n| n == name).unwrap_or(0);
                        let nm = if side == 0 {
                            String::new()
                        } else {
                            name.clone()
                        };
                        let mut line = Line::new(nm, PlotPoints::from(pts))
                            .color(theme::series_color(ci).gamma_multiply(if side == 0 {
                                0.7
                            } else {
                                1.0
                            }))
                            .width(if side == 0 { 1.4_f32 } else { 1.9_f32 });
                        if side == 0 {
                            line = line.style(LineStyle::dashed_dense());
                        }
                        pu.line(line);
                    }
                    let env: Vec<[f64; 2]> = sol
                        .curve
                        .iter()
                        .filter_map(|c| c.required.map(|v| [c.ws * k, v]))
                        .collect();
                    let mut e = Line::new(format!("feasible above [{tag}]"), PlotPoints::from(env))
                        .width(if side == 0 { 2.2_f32 } else { 3.2_f32 })
                        .color(if side == 0 { p.dim } else { p.good });
                    if side == 0 {
                        e = e.style(LineStyle::dashed_loose());
                    }
                    pu.line(e);
                }
                let (da, db) = (sol_a.design.as_ref(), sol_b.design.as_ref());
                if let (Some(a), Some(b)) = (da, db) {
                    pu.line(
                        Line::new(
                            "design moved (A to B)",
                            PlotPoints::from(vec![[a.ws * k, a.loading], [b.ws * k, b.loading]]),
                        )
                        .color(p.accent)
                        .width(2.0_f32),
                    );
                }
                if let Some(a) = da {
                    pu.points(
                        Points::new("design A", vec![[a.ws * k, a.loading]])
                            .radius(7.0_f32)
                            .filled(false)
                            .color(p.accent),
                    );
                }
                if let Some(b) = db {
                    pu.points(
                        Points::new("design B", vec![[b.ws * k, b.loading]])
                            .radius(7.0_f32)
                            .color(p.warn),
                    );
                }
            });
    });
}

// ---- inputs ----

fn kind_color(k: ChangeKind, p: &theme::Pal) -> Color32 {
    match k {
        ChangeKind::Added => p.good,
        ChangeKind::Removed => p.bad,
        ChangeKind::Changed => p.warn,
    }
}

fn inputs_view(
    ui: &mut egui::Ui,
    l: &Loaded,
    units: UnitSystem,
    filter: &mut String,
    p: &theme::Pal,
) {
    let d = &l.cmp.params;
    if d.is_empty() {
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label("No input differs. Formatting, comments and the unit a value was written in are ignored.");
        });
        return;
    }
    theme::caption(ui, "Inputs are compared by value, not by text: reformatting or writing 5000 ft as 1524 m is not a change. Constraints are matched by name.", "versions.inputs");
    if !d.constraints.is_empty() {
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::card_title(ui, "Constraints");
            ui.horizontal_wrapped(|ui| {
                for c in &d.constraints {
                    let (word, col) = match c.status {
                        ConstraintStatus::Added => ("added", p.good),
                        ConstraintStatus::Removed => ("removed", p.bad),
                        ConstraintStatus::Enabled => ("enabled", p.good),
                        ConstraintStatus::Disabled => ("disabled", p.bad),
                        ConstraintStatus::Modified => ("changed", p.warn),
                    };
                    egui::Frame::NONE
                        .fill(col.gamma_multiply(0.12))
                        .stroke(Stroke::new(1.0_f32, col.gamma_multiply(0.5)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{}  {word}", c.name))
                                    .small()
                                    .color(col),
                            );
                        })
                        .response
                        .on_hover_text(if c.fields.is_empty() {
                            String::new()
                        } else {
                            c.fields.join(", ")
                        });
                }
            });
        });
        ui.add_space(6.0);
    }
    ui.add(
        egui::TextEdit::singleline(filter)
            .hint_text("Filter inputs")
            .desired_width(260.0),
    );
    let q = filter.to_lowercase();
    for (g, items) in d.groups() {
        let items: Vec<&Change> = items
            .into_iter()
            .filter(|c| q.is_empty() || c.path.to_lowercase().contains(&q))
            .collect();
        if items.is_empty() {
            continue;
        }
        egui::CollapsingHeader::new(
            RichText::new(format!("{}  ({})", group_title(&g), items.len())).strong(),
        )
        .default_open(true)
        .id_salt(("vgrp", &g))
        .show(ui, |ui| {
            for c in items {
                change_row(ui, c, units, p);
            }
        });
    }
}

fn change_row(ui: &mut egui::Ui, c: &Change, units: UnitSystem, p: &theme::Pal) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let col = kind_color(c.kind, p);
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(4),
            p.card_hover.gamma_multiply(0.6),
        );
    }
    ui.painter().rect_filled(
        Rect::from_min_size(rect.min + vec2(0.0, 3.0), vec2(3.0, rect.height() - 6.0)),
        CornerRadius::same(2),
        col,
    );
    let cy = rect.center().y;
    let clip = ui.painter().with_clip_rect(Rect::from_min_max(
        rect.min,
        Pos2::new(rect.left() + 270.0, rect.bottom()),
    ));
    let label = if c.entity.is_some() {
        c.label()
    } else {
        c.field.clone()
    };
    clip.text(
        Pos2::new(rect.left() + 10.0, cy),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        p.text,
    );
    let x = rect.left() + 280.0;
    let (old, new) = (c.old_text(units), c.new_text(units));
    let g_old = ui
        .painter()
        .layout_no_wrap(old, FontId::monospace(12.0), p.dim);
    let w_old = g_old.size().x;
    ui.painter()
        .galley(Pos2::new(x, cy - g_old.size().y * 0.5), g_old, p.dim);
    ui.painter().text(
        Pos2::new(x + w_old + 8.0, cy),
        Align2::LEFT_CENTER,
        "to",
        FontId::proportional(11.0),
        p.dim,
    );
    let g_new = ui
        .painter()
        .layout_no_wrap(new, FontId::monospace(12.0), col);
    let nx = x + w_old + 26.0;
    let w_new = g_new.size().x;
    ui.painter()
        .galley(Pos2::new(nx, cy - g_new.size().y * 0.5), g_new, col);
    if let Some(pc) = c.pct {
        ui.painter().text(
            Pos2::new(nx + w_new + 10.0, cy),
            Align2::LEFT_CENTER,
            format!("{pc:+.1}%"),
            FontId::proportional(11.0),
            p.dim,
        );
    }
    if c.kind != ChangeKind::Changed {
        ui.painter().text(
            Pos2::new(rect.right() - 4.0, cy),
            Align2::RIGHT_CENTER,
            if c.kind == ChangeKind::Added {
                "added"
            } else {
                "removed"
            },
            FontId::proportional(11.0),
            col,
        );
    }
}

// ---- causes ----

#[allow(clippy::too_many_arguments)]
fn causes_view(
    ui: &mut egui::Ui,
    l: &Loaded,
    at: Option<&Attribution>,
    progress: Option<(usize, usize)>,
    metric: &mut String,
    units: UnitSystem,
    age: f64,
    p: &theme::Pal,
) {
    let prop = l.cmp.result.propeller;
    theme::caption(ui, "Each changed input is replayed on its own, from A towards B and from B back towards A, and the two estimates are averaged. What the shares do not explain is shown as the interaction between inputs.", "versions.causes");
    let Some(at) = at else {
        if let Some((d, t)) = progress {
            ui.add(
                egui::ProgressBar::new(d as f32 / t.max(1) as f32)
                    .text(format!("Replaying changes {d} of {t}"))
                    .animate(true),
            );
        } else {
            ui.add(egui::Spinner::new());
        }
        return;
    };
    if let Some(n) = &at.note {
        ui.label(n);
        return;
    }
    ui.horizontal(|ui| {
        ui.label("Explain");
        let cur = at
            .metric(metric)
            .or_else(|| at.metrics.first())
            .map(|m| m.label.clone())
            .unwrap_or_default();
        egui::ComboBox::from_id_salt("vcauses_metric")
            .selected_text(cur)
            .show_ui(ui, |ui| {
                for m in &at.metrics {
                    ui.selectable_value(metric, m.key.clone(), &m.label);
                }
            });
        if at.merged {
            ui.label(
                RichText::new(format!(
                    "{} changes, merged by constraint or section",
                    at.n_changes
                ))
                .small()
                .weak(),
            );
        }
    });
    let Some(m) = at.metric(metric).or_else(|| at.metrics.first()) else {
        return;
    };
    let k = theme::ease_out_cubic((age / 0.7).clamp(0.0, 1.0)) as f32;
    if k < 1.0 {
        ui.ctx().request_repaint();
    }
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        waterfall_chart(ui, m, prop, units, k, p);
    });
    ui.add_space(6.0);
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, "Shares");
        for c in m.sorted() {
            ui.horizontal(|ui| {
                name_cell(ui, 260.0, RichText::new(&c.label).small())
                    .on_hover_text(c.paths.join("\n"));
                match c.value {
                    Some(v) => {
                        ui.label(
                            RichText::new(format_delta(m.kind, v, units, prop))
                                .small()
                                .color(share_color(m, v, p)),
                        );
                        if m.total != 0.0 {
                            ui.label(RichText::new(pct_text(v, m.total)).small().weak());
                        }
                    }
                    None => {
                        ui.label(
                            RichText::new("makes the design infeasible")
                                .small()
                                .color(p.bad),
                        );
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            name_cell(
                ui,
                260.0,
                RichText::new("interaction between inputs")
                    .small()
                    .italics(),
            );
            ui.label(
                RichText::new(format_delta(m.kind, m.residual, units, prop))
                    .small()
                    .weak(),
            );
            if m.total != 0.0 {
                ui.label(RichText::new(pct_text(m.residual, m.total)).small().weak());
            }
        });
    });
}

/// Fixed-width, left-aligned, truncated label.
fn name_cell(ui: &mut egui::Ui, w: f32, text: RichText) -> egui::Response {
    ui.allocate_ui_with_layout(
        vec2(w, 16.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| ui.add(egui::Label::new(text).truncate()),
    )
    .inner
}

fn pct_text(v: f64, total: f64) -> String {
    let p = (v / total * 100.0).round();
    format!("{}%", if p == 0.0 { 0.0 } else { p })
}

fn share_color(m: &MetricAttribution, v: f64, p: &theme::Pal) -> Color32 {
    let better = METRIC_BETTER
        .iter()
        .find(|(k, _)| *k == m.key)
        .map_or(Better::Neutral, |x| x.1);
    match better {
        Better::Lower => {
            if v > 0.0 {
                p.bad
            } else {
                p.good
            }
        }
        Better::Higher => {
            if v > 0.0 {
                p.good
            } else {
                p.bad
            }
        }
        Better::Neutral => p.accent,
    }
}

const METRIC_BETTER: &[(&str, Better)] = &[
    ("objective", Better::Lower),
    ("w0", Better::Lower),
    ("empty", Better::Lower),
    ("fuel", Better::Lower),
    ("wing", Better::Lower),
    ("engine", Better::Lower),
    ("fixed", Better::Lower),
    ("wing_area", Better::Lower),
    ("installed", Better::Lower),
    ("fuel_fraction", Better::Lower),
];

fn waterfall_chart(
    ui: &mut egui::Ui,
    m: &MetricAttribution,
    prop: bool,
    units: UnitSystem,
    k: f32,
    p: &theme::Pal,
) {
    theme::card_title(ui, &format!("{}: from A to B", m.label));
    let sorted = m.sorted();
    let parts: Vec<f64> = sorted.iter().map(|c| c.value.unwrap_or(0.0)).collect();
    let steps = waterfall(m.a, &parts, m.residual);
    let (mut lo, mut hi) = (m.a.min(m.b), m.a.max(m.b));
    for (s, e) in &steps {
        lo = lo.min(*s).min(*e);
        hi = hi.max(*s).max(*e);
    }
    let pad = ((hi - lo) * 0.06).max(1e-9);
    let (lo, hi) = (lo - pad, hi + pad);
    let rows = steps.len();
    let rh = 24.0;
    let label_w = 230.0;
    let val_w = 110.0;
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), rh * (rows as f32 + 2.0) + 8.0),
        Sense::hover(),
    );
    let x0 = rect.left() + label_w;
    let x1 = (rect.right() - val_w).max(x0 + 60.0);
    let sx = |v: f64| x0 + ((v - lo) / (hi - lo)) as f32 * (x1 - x0);
    let pt = ui.painter();
    let font = FontId::proportional(12.0);
    // Start and end markers.
    for (i, (label, v, col)) in [("A (start)", m.a, p.accent), ("B (end)", m.b, p.warn)]
        .iter()
        .enumerate()
    {
        let y = if i == 0 {
            rect.top() + rh * 0.5
        } else {
            rect.top() + rh * (rows as f32 + 1.5) + 4.0
        };
        pt.text(
            Pos2::new(rect.left() + 2.0, y),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            p.text,
        );
        pt.circle_filled(Pos2::new(sx(*v), y), 5.0, *col);
        pt.text(
            Pos2::new(sx(*v) + 10.0, y),
            Align2::LEFT_CENTER,
            format_metric(m.kind, *v, units, prop),
            font.clone(),
            *col,
        );
        let line_x = sx(*v);
        pt.line_segment(
            [
                Pos2::new(line_x, rect.top() + rh),
                Pos2::new(line_x, rect.top() + rh * (rows as f32 + 1.0) + 4.0),
            ],
            Stroke::new(1.0_f32, col.gamma_multiply(0.35)),
        );
    }
    for (i, (s, e)) in steps.iter().enumerate() {
        let y = rect.top() + rh * (i as f32 + 1.5) + 2.0;
        let is_res = i == rows - 1;
        let (label, val, infeasible) = if is_res {
            ("interaction between inputs".to_string(), m.residual, false)
        } else {
            (sorted[i].label.clone(), parts[i], sorted[i].infeasible)
        };
        let clip = pt.with_clip_rect(Rect::from_min_max(
            Pos2::new(rect.left(), y - rh * 0.5),
            Pos2::new(x0 - 8.0, y + rh * 0.5),
        ));
        clip.text(
            Pos2::new(rect.left() + 2.0, y),
            Align2::LEFT_CENTER,
            &label,
            font.clone(),
            if is_res { p.dim } else { p.text },
        );
        let col = if is_res {
            p.dim
        } else {
            share_color(m, val, p)
        };
        // Bars grow from their own start point.
        let (a, b) = (sx(*s), sx(s + (e - s) * k as f64));
        let bar = Rect::from_min_max(
            Pos2::new(a.min(b), y - 7.0),
            Pos2::new(a.max(b).max(a.min(b) + 1.5), y + 7.0),
        );
        pt.rect_filled(
            bar,
            CornerRadius::same(3),
            col.gamma_multiply(if is_res { 0.45 } else { 0.9 }),
        );
        if is_res {
            // Hatch the residual so it reads as "unexplained".
            let mut x = bar.left();
            while x < bar.right() {
                pt.line_segment(
                    [
                        Pos2::new(x, bar.bottom()),
                        Pos2::new((x + 7.0).min(bar.right()), bar.top()),
                    ],
                    Stroke::new(1.0_f32, p.bg.gamma_multiply(0.5)),
                );
                x += 6.0;
            }
        }
        // Thin connector to the next bar.
        if i + 1 < rows {
            pt.line_segment(
                [Pos2::new(sx(*e), y + 7.0), Pos2::new(sx(*e), y + rh - 7.0)],
                Stroke::new(1.0_f32, p.border),
            );
        }
        let txt = if infeasible {
            "infeasible".to_string()
        } else {
            format_delta(m.kind, val, units, prop)
        };
        pt.text(
            Pos2::new(rect.right() - 2.0, y),
            Align2::RIGHT_CENTER,
            txt,
            font.clone(),
            if infeasible { p.bad } else { col },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_saturates_at_fifty_percent() {
        assert_eq!(bar_fraction(0.0), 0.0);
        assert_eq!(bar_fraction(25.0), 0.5);
        assert_eq!(bar_fraction(-80.0), 1.0);
    }

    #[test]
    fn waterfall_runs_from_a_to_b() {
        let s = waterfall(100.0, &[10.0, -4.0], 1.0);
        assert_eq!(s, vec![(100.0, 110.0), (110.0, 106.0), (106.0, 107.0)]);
        assert_eq!(s.last().unwrap().1, 107.0);
    }

    #[test]
    fn lanes_are_spaced() {
        assert!(lane_x(0.0, 1) > lane_x(0.0, 0));
    }

    #[test]
    fn unsaved_projects_get_a_config_folder() {
        let d = dir_for("");
        assert!(d.to_string_lossy().ends_with("unsaved.acd-snapshots"));
        let d = dir_for("/a/b/plane.toml");
        assert_eq!(d, PathBuf::from("/a/b/plane.acd-snapshots"));
    }

    #[test]
    fn the_first_snapshot_is_compared_with_the_working_copy() {
        assert!(after_save(None, "a".into()) == (Some(Sel::Snap("a".into())), Sel::Current));
        assert!(
            after_save(Some("a".into()), "b".into())
                == (Some(Sel::Snap("a".into())), Sel::Snap("b".into()))
        );
    }

    #[test]
    fn fingerprint_tracks_changes() {
        let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let mut q = p.clone();
        assert_eq!(fingerprint(&p), fingerprint(&q));
        q.aero.cd0 += 0.001;
        assert_ne!(fingerprint(&p), fingerprint(&q));
    }
}
