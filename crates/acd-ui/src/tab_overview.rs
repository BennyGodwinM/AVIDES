//! Overview dashboard tab. Owned by the overview/theme developer.

use crate::theme::{self, Pal, Tween};
use crate::{help, Ctx};
use acd_core::solve::DesignPoint;
use acd_core::units::{Dim, UnitSystem};
use acd_core::Solution;
use eframe::egui::{
    self, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Layout, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder,
};

/// Tab the dashboard wants the shell to switch to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabRequest {
    Diagram,
    Surface,
    Buildup,
}

const GAP: f32 = 12.0;
/// A change this long after the previous one starts a new comparison baseline.
const SETTLE_S: f64 = 1.5;
const N_KPI: usize = 7;

// KPI indices.
const K_WEIGHT: usize = 0;
const K_WS: usize = 1;
const K_LOAD: usize = 2;
const K_AREA: usize = 3;
const K_INSTALLED: usize = 4;
const K_LD: usize = 5;
const K_MARGIN: usize = 6;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Kpis {
    /// SI values; `None` where the quantity does not exist (no design, no cruise segment, ...).
    pub vals: [Option<f64>; N_KPI],
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarginRow {
    pub name: String,
    /// Slack in percent of the envelope; `None` when the requirement is unreachable.
    pub pct: Option<f64>,
    pub active: bool,
    /// True for wing-loading ceilings (slack measured in W/S rather than T/W).
    pub ws_limit: bool,
}

/// Slack of every requirement at the design point, tightest first.
pub fn margin_rows(s: &Solution, d: &DesignPoint) -> Vec<MarginRow> {
    let mut rows: Vec<MarginRow> = d
        .per_constraint
        .iter()
        .map(|(n, v)| MarginRow {
            name: n.clone(),
            pct: v.map(|v| 100.0 * (d.loading - v) / d.loading),
            active: d.active.contains(n),
            ws_limit: false,
        })
        .collect();
    for (n, lim) in &s.wing_loading_limits {
        let pct = 100.0 * (lim - d.ws) / lim;
        rows.push(MarginRow {
            name: n.clone(),
            pct: Some(pct),
            active: pct < 0.5,
            ws_limit: true,
        });
    }
    rows.sort_by(|a, b| {
        a.pct
            .unwrap_or(f64::INFINITY)
            .total_cmp(&b.pct.unwrap_or(f64::INFINITY))
    });
    rows
}

/// Smallest slack among requirements that are not binding (headroom before the next one binds).
pub fn spare_margin(rows: &[MarginRow]) -> Option<&MarginRow> {
    rows.iter()
        .filter(|r| !r.active && r.pct.is_some())
        .min_by(|a, b| a.pct.unwrap().total_cmp(&b.pct.unwrap()))
}

/// Cruise L/D at the design point: the best lift-to-drag over the mission segments.
pub fn cruise_ld(d: &DesignPoint) -> Option<f64> {
    d.sized
        .mission
        .segments
        .iter()
        .filter_map(|s| s.l_over_d)
        .fold(None, |a: Option<f64>, v| Some(a.map_or(v, |x| x.max(v))))
}

pub fn kpis(s: &Solution) -> Kpis {
    let mut k = Kpis::default();
    if let Some(d) = &s.design {
        let rows = margin_rows(s, d);
        k.vals = [
            Some(d.objective),
            Some(d.ws),
            Some(d.loading),
            Some(d.wing_area),
            Some(d.installed),
            cruise_ld(d),
            spare_margin(&rows).and_then(|r| r.pct),
        ];
    }
    k
}

/// "T/W 0.31", or "P/W 0.077 hp/lbf" for a power loading in the project's units.
fn loading_text(axis: &str, units: UnitSystem, si: f64) -> String {
    if !axis.starts_with("P/W") {
        return format!("{axis} {si:.2}");
    }
    let (v, unit) = kpi_text(K_LOAD, units, true, si);
    format!("P/W {v} {unit}")
}

/// Value and unit text of KPI `idx` for SI value `v`.
pub fn kpi_text(idx: usize, units: UnitSystem, propeller: bool, v: f64) -> (String, String) {
    let simple = |dim: Dim| {
        let (x, u) = units.show(dim, v);
        (theme::fmt_num(x), u.to_string())
    };
    match idx {
        K_WEIGHT => simple(Dim::Mass),
        K_WS => simple(Dim::WingLoading),
        K_LOAD if propeller => match units {
            UnitSystem::Si => (theme::fmt_num(v), "W/N".into()),
            // 1 W/N = 0.0059652 hp/lbf.
            UnitSystem::Imperial => (theme::fmt_num(v * 0.005_965_2), "hp/lbf".into()),
        },
        K_LOAD => (theme::fmt_num(v), String::new()),
        K_AREA => simple(Dim::Area),
        K_INSTALLED if propeller => match units {
            UnitSystem::Si => (theme::fmt_num(v / 1000.0), "kW".into()),
            UnitSystem::Imperial => (theme::fmt_num(v / 745.699_87), "hp".into()),
        },
        K_INSTALLED => simple(Dim::Force),
        K_LD => (format!("{v:.1}"), String::new()),
        _ => (format!("{v:.1}"), "%".into()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Better {
    Lower,
    Higher,
    Neutral,
}

fn better(idx: usize) -> Better {
    match idx {
        K_WEIGHT | K_LOAD | K_AREA | K_INSTALLED => Better::Lower,
        K_LD | K_MARGIN => Better::Higher,
        _ => Better::Neutral,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Delta {
    /// Absolute relative change in percent.
    pub pct: f64,
    pub up: bool,
}

/// Relative change from `prev` to `cur`; `None` when it is below display resolution.
pub fn delta(prev: f64, cur: f64) -> Option<Delta> {
    if !prev.is_finite() || !cur.is_finite() || prev.abs() < 1e-12 {
        return None;
    }
    let pct = 100.0 * (cur - prev) / prev.abs();
    (pct.abs() >= 0.05).then_some(Delta {
        pct: pct.abs(),
        up: pct > 0.0,
    })
}

pub fn delta_text(d: Delta) -> String {
    if d.pct >= 100.0 {
        format!("{:.0}%", d.pct)
    } else if d.pct >= 10.0 {
        format!("{:.1}%", d.pct)
    } else {
        format!("{:.2}%", d.pct)
    }
}

/// `Some(true)` when the change is an improvement, `Some(false)` when it is not, `None` for neutral metrics.
pub fn delta_good(b: Better, d: Delta) -> Option<bool> {
    match b {
        Better::Lower => Some(!d.up),
        Better::Higher => Some(d.up),
        Better::Neutral => None,
    }
}

/// Number of KPI card columns for a content width.
pub fn kpi_columns(width: f32) -> usize {
    if width >= 1180.0 {
        7
    } else if width >= 600.0 {
        4
    } else if width >= 380.0 {
        2
    } else {
        1
    }
}

pub struct State {
    cur: Option<Kpis>,
    base: Option<Kpis>,
    last_change: f64,
    tweens: [Tween; N_KPI],
    dp: [Tween; 2],
}

impl Default for State {
    fn default() -> Self {
        State {
            cur: None,
            base: None,
            last_change: f64::NEG_INFINITY,
            tweens: [Tween::default(); N_KPI],
            dp: [Tween::default(); 2],
        }
    }
}

impl State {
    /// Register the newest solution; keeps the comparison baseline across a burst of quick edits
    /// (slider drags) so the delta reads as "what my whole adjustment did".
    fn observe(&mut self, now: f64, k: Kpis) {
        if self.cur == Some(k) {
            return;
        }
        if let Some(old) = self.cur {
            if now - self.last_change > SETTLE_S || self.base.is_none() {
                self.base = Some(old);
            }
        }
        self.cur = Some(k);
        self.last_change = now;
    }
}

struct KpiMeta {
    title: String,
    help: &'static str,
    tip: &'static str,
    goto: TabRequest,
}

fn kpi_meta(s: &Solution, propeller: bool) -> [KpiMeta; N_KPI] {
    [
        KpiMeta { title: format!("Min {}", s.objective_label), help: "overview.kpi.weight", tip: "Smallest value of the chosen objective along the feasible boundary. Click for the 3D surface.", goto: TabRequest::Surface },
        KpiMeta { title: "Wing loading W/S".into(), help: "overview.kpi.loading", tip: "Takeoff weight per wing area at the design point. Click for the constraint diagram.", goto: TabRequest::Diagram },
        KpiMeta {
            title: format!("{} loading", if propeller { "P/W" } else { "T/W" }),
            help: "overview.kpi.loading",
            tip: "Installed power or thrust per unit weight needed by the binding constraint.",
            goto: TabRequest::Diagram,
        },
        KpiMeta { title: "Wing area".into(), help: "overview.kpi.wing_area", tip: "Takeoff weight divided by W/S. Click for the weight buildup.", goto: TabRequest::Buildup },
        KpiMeta {
            title: if propeller { "Installed power".into() } else { "Installed thrust".into() },
            help: "overview.kpi.thrust",
            tip: "Sea-level static value of the loading times takeoff weight.",
            goto: TabRequest::Buildup,
        },
        KpiMeta { title: "Cruise L/D".into(), help: "overview.kpi.ld", tip: "Best lift-to-drag over the cruise segments at the design wing loading.", goto: TabRequest::Buildup },
        KpiMeta {
            title: "Spare margin".into(),
            help: "overview.kpi.margin",
            tip: "Slack of the tightest requirement that is not binding: how far you can push before the next one takes over.",
            goto: TabRequest::Diagram,
        },
    ]
}

/// Draw the dashboard; returns the tab the user asked to jump to.
pub fn show(state: &mut State, ui: &mut Ui, ctx: &Ctx) -> Option<TabRequest> {
    let p = theme::pal(ui.ctx());
    let mut goto = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            header(ui, ctx, &p);
            ui.add_space(6.0);
            if let Some(s) = ctx.solution {
                for n in s
                    .notes
                    .iter()
                    .filter(|n| n.to_lowercase().contains("placeholder"))
                {
                    ui.colored_label(p.warn, format!("⚠ {n}"));
                }
            }
            match ctx.solution {
                None => skeleton(ui),
                Some(s) => goto = dashboard(state, ui, ctx, s, &p),
            }
            ui.add_space(8.0);
        });
    goto
}

fn header(ui: &mut Ui, ctx: &Ctx, p: &Pal) {
    let title = |ui: &mut Ui| {
        ui.label(RichText::new(&ctx.project.name).heading().strong());
        ui.label(
            RichText::new(format!(
                "{} · {} · {}",
                ctx.project.layout.kind.label(),
                ctx.project.method.label(),
                ctx.project.weight_model.label()
            ))
            .small()
            .color(p.dim),
        );
    };
    let status = |ui: &mut Ui| {
        let threads = crate::plat::threads();
        let txt = if ctx.solving {
            format!("solving on {threads} threads…")
        } else {
            format!("solved in {:.1} ms on {threads} threads", ctx.solve_ms)
        };
        let dot = if ctx.solving { p.warn } else { p.good };
        let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.5, dot);
        ui.label(RichText::new(txt).small().color(p.dim));
    };
    if ui.available_width() < 640.0 {
        // Narrow window: stack the status line under the title so they cannot overlap.
        ui.vertical(|ui| {
            title(ui);
            ui.horizontal(status);
        });
        return;
    }
    ui.horizontal(|ui| {
        ui.vertical(title);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Right-to-left: label first, then the dot, so build it in reverse.
            let threads = crate::plat::threads();
            let txt = if ctx.solving {
                format!("solving on {threads} threads…")
            } else {
                format!("solved in {:.1} ms on {threads} threads", ctx.solve_ms)
            };
            let dot = if ctx.solving { p.warn } else { p.good };
            ui.label(RichText::new(txt).small().color(p.dim));
            let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 3.5, dot);
        });
    });
}

fn skeleton(ui: &mut Ui) {
    let w = ui.available_width();
    let cols = kpi_columns(w);
    let cw = (w - GAP * (cols as f32 - 1.0)) / cols as f32;
    let rows = N_KPI.div_ceil(cols);
    for r in 0..rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for _ in 0..cols.min(N_KPI - r * cols) {
                theme::skeleton(ui, vec2(cw, 112.0));
            }
        });
    }
    ui.add_space(GAP - ui.spacing().item_spacing.y);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let half = (w - GAP) / 2.0;
        theme::skeleton(ui, vec2(half, 250.0));
        theme::skeleton(ui, vec2(half, 250.0));
    });
    theme::skeleton(ui, vec2(w, 140.0));
}

fn dashboard(
    state: &mut State,
    ui: &mut Ui,
    ctx: &Ctx,
    s: &Solution,
    p: &Pal,
) -> Option<TabRequest> {
    let now = ui.input(|i| i.time);
    let k = kpis(s);
    state.observe(now, k);
    let mut goto = None;
    let propeller = ctx.project.propulsion.is_propeller();
    let units = ctx.units;
    let Some(d) = &s.design else {
        theme::card_frame(ui.ctx()).stroke(Stroke::new(1.0_f32, p.bad)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("No feasible design point").strong().color(p.bad));
                crate::help::link(ui, "errors.infeasible", "What does this mean?");
            });
            ui.label("Relax a constraint, lower a requirement or widen the sweep range in the editor, then the dashboard fills in.");
            for n in &s.notes {
                ui.label(RichText::new(n).color(p.warn));
            }
        });
        return None;
    };
    let rows = margin_rows(s, d);
    let spare = spare_margin(&rows).map(|r| r.name.clone());

    // ----- KPI cards -----
    let w = ui.available_width();
    let cols = kpi_columns(w);
    let cw = (w - GAP * (cols as f32 - 1.0)) / cols as f32;
    let ch = 112.0;
    let meta = kpi_meta(s, propeller);
    let origin = ui.cursor().min;
    let nrows = N_KPI.div_ceil(cols);
    #[allow(clippy::needless_range_loop)]
    for i in 0..N_KPI {
        let (r, c) = (i / cols, i % cols);
        let rect = Rect::from_min_size(
            origin + vec2(c as f32 * (cw + GAP), r as f32 * (ch + GAP)),
            vec2(cw, ch),
        );
        let target = k.vals[i];
        let shown = target.map(|t| theme::animate(ui.ctx(), &mut state.tweens[i], t));
        let dlt = match (state.base.and_then(|b| b.vals[i]), target) {
            (Some(b), Some(t)) => delta(b, t),
            _ => None,
        };
        let m = &meta[i];
        let sub = if i == K_MARGIN {
            spare.clone().map(|n| format!("before {n} binds"))
        } else {
            None
        };
        let resp = card(ui, rect, Id::new(("kpi", i)), p, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                theme::card_title(ui, &m.title);
                help::tip(ui, m.help);
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                match shown {
                    Some(v) => {
                        let (txt, unit) = kpi_text(i, units, propeller, v);
                        ui.label(RichText::new(txt).size(25.0).strong());
                        ui.label(RichText::new(unit).color(p.dim));
                    }
                    None => {
                        ui.label(RichText::new("–").size(25.0).color(p.dim));
                    }
                }
            });
            ui.horizontal(|ui| {
                if let Some(dl) = dlt {
                    let col = match delta_good(better(i), dl) {
                        Some(true) => p.good,
                        Some(false) => p.warn,
                        None => p.dim,
                    };
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 12.0), Sense::hover());
                    theme::triangle(ui, r.center(), dl.up, 8.0, col);
                    ui.label(RichText::new(delta_text(dl)).small().strong().color(col));
                    ui.label(RichText::new("vs before").small().color(p.dim));
                } else if let Some(sub) = &sub {
                    ui.label(
                        RichText::new(ellipsize(sub, cw - 28.0, 11.5))
                            .small()
                            .color(p.dim),
                    );
                } else {
                    ui.label(RichText::new("no change").small().color(p.dim));
                }
            });
        });
        let resp = resp.on_hover_text(m.tip);
        if resp.clicked() {
            goto = Some(m.goto);
        }
    }
    ui.allocate_space(vec2(w, nrows as f32 * (ch + GAP) - GAP));
    ui.add_space(GAP - ui.spacing().item_spacing.y + 2.0);

    // ----- diagram + buildup -----
    let two = w >= 760.0;
    let row_h = 290.0;
    let (rect_a, rect_b) = split_row(ui, w, row_h, two);
    let resp = card(ui, rect_a, Id::new("thumb"), p, |ui| {
        ui.horizontal(|ui| {
            theme::card_title(ui, "Constraint diagram");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("open").small().color(p.accent))
            });
        });
        thumbnail(state, ui, s, d, units, p);
    });
    if resp.clicked() {
        goto = Some(TabRequest::Diagram);
    }
    resp.on_hover_text("Click to open the full constraint diagram");
    let resp = card(ui, rect_b, Id::new("stack"), p, |ui| {
        ui.horizontal(|ui| {
            theme::card_title(ui, "Weight buildup");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("open").small().color(p.accent))
            });
        });
        weight_bar(ui, d, units, p);
    });
    if resp.clicked() {
        goto = Some(TabRequest::Buildup);
    }
    resp.on_hover_text("Click to open the weight buildup tab");
    ui.add_space(GAP - ui.spacing().item_spacing.y + 2.0);

    // ----- margins + notes/methods -----
    let mh = 64.0 + rows.len() as f32 * 28.0;
    let side_h = 48.0
        + checks_card_height(s)
        + s.notes.len() as f32 * 48.0
        + if ctx.results.len() > 1 {
            76.0 + ctx.results.len() as f32 * 28.0
        } else {
            0.0
        }
        + if s.notes.is_empty() && ctx.results.len() <= 1 {
            60.0
        } else {
            0.0
        };
    let (rect_a, rect_b) = split_row(
        ui,
        w,
        mh.max(120.0).max(if two { side_h } else { 0.0 }),
        two,
    );
    let resp = card(ui, rect_a, Id::new("margins"), p, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            theme::card_title(ui, "Margins at the design point");
        });
        margins_strip(ui, &rows, p);
    });
    if resp.clicked() {
        goto = Some(TabRequest::Diagram);
    }
    resp.on_hover_text(
        "Slack of each requirement against the envelope. The highlighted ones set the design.",
    );
    if two {
        let mut ui2 = ui.new_child(
            UiBuilder::new()
                .max_rect(rect_b)
                .layout(Layout::top_down(Align::Min)),
        );
        side_cards(&mut ui2, ctx, s, p);
    }
    if !two {
        ui.add_space(GAP);
        side_cards(ui, ctx, s, p);
    }
    goto
}

/// Reserve one row of height `h` and return its (left, right) rects; stacked when `!two`.
fn split_row(ui: &mut Ui, w: f32, h: f32, two: bool) -> (Rect, Rect) {
    if two {
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let half = (w - GAP) / 2.0;
        (
            Rect::from_min_size(r.min, vec2(half, h)),
            Rect::from_min_size(r.min + vec2(half + GAP, 0.0), vec2(half, h)),
        )
    } else {
        let (a, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        ui.add_space(GAP - ui.spacing().item_spacing.y);
        let (b, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        (a, b)
    }
}

/// Card with a hover highlight; the response is created before the content so inner widgets win clicks.
fn card(ui: &mut Ui, rect: Rect, id: Id, p: &Pal, add: impl FnOnce(&mut Ui)) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    let a = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), resp.hovered(), 0.12);
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::RADIUS),
        p.card.lerp_to_gamma(p.card_hover, a),
        Stroke::new(
            1.0_f32,
            p.border.lerp_to_gamma(p.accent.gamma_multiply(0.65), a),
        ),
        StrokeKind::Inside,
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink(14.0))
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(rect.shrink(1.0).intersect(ui.clip_rect()));
    add(&mut child);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn thumbnail(
    state: &mut State,
    ui: &mut Ui,
    s: &Solution,
    d: &DesignPoint,
    units: UnitSystem,
    p: &Pal,
) {
    let size = vec2(
        ui.available_width(),
        (ui.available_height() - 4.0).max(60.0),
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    let plot = rect.shrink2(vec2(2.0, 4.0));
    let (Some(first), Some(last)) = (s.curve.first(), s.curve.last()) else {
        return;
    };
    let (x0, x1) = (first.ws, last.ws);
    let env_max = s
        .curve
        .iter()
        .filter_map(|c| c.required)
        .fold(0.0_f64, f64::max);
    let ymax = s
        .surface
        .loading
        .last()
        .copied()
        .unwrap_or(env_max * 1.4)
        .max(env_max * 1.05)
        .max(1e-9);
    let fx = |ws: f64| plot.left() + ((ws - x0) / (x1 - x0).max(1e-12)) as f32 * plot.width();
    let fy = |l: f64| plot.bottom() - (l / ymax).clamp(0.0, 1.0) as f32 * plot.height();
    painter.rect_stroke(
        plot,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );

    // Wing-loading ceilings: shade what is excluded to the right.
    if let Some((_, lim)) = s
        .wing_loading_limits
        .iter()
        .filter(|(_, l)| *l < x1 * 1.0001)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    {
        let r = Rect::from_min_max(Pos2::new(fx(*lim), plot.top()), plot.right_bottom());
        painter.rect_filled(r, 0.0, p.dim.gamma_multiply(0.14));
        painter.line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.0_f32, p.dim));
    }
    // Feasible region: above the envelope.
    let mut mesh = egui::epaint::Mesh::default();
    let tint = p.good.gamma_multiply(0.20);
    let mut prev: Option<u32> = None;
    for c in &s.curve {
        match c.required {
            Some(r) => {
                let i = mesh.vertices.len() as u32;
                mesh.colored_vertex(Pos2::new(fx(c.ws), fy(r)), tint);
                mesh.colored_vertex(Pos2::new(fx(c.ws), plot.top()), tint);
                if let Some(pi) = prev {
                    mesh.add_triangle(pi, pi + 1, i);
                    mesh.add_triangle(pi + 1, i + 1, i);
                }
                prev = Some(i);
            }
            None => prev = None,
        }
    }
    painter.add(mesh);
    // Constraint curves.
    for (ci, _) in s.constraint_names.iter().enumerate() {
        let mut run: Vec<Pos2> = Vec::new();
        let col = theme::series_color(ci).gamma_multiply(0.9);
        let flush = |run: &mut Vec<Pos2>| {
            if run.len() > 1 {
                painter.add(egui::Shape::line(
                    std::mem::take(run),
                    Stroke::new(1.3_f32, col),
                ));
            }
            run.clear();
        };
        for c in &s.curve {
            match c.per_constraint.get(ci).copied().flatten() {
                Some(v) if v <= ymax * 1.5 => run.push(Pos2::new(fx(c.ws), fy(v))),
                _ => flush(&mut run),
            }
        }
        flush(&mut run);
    }
    let env: Vec<Pos2> = s
        .curve
        .iter()
        .filter_map(|c| c.required.map(|r| Pos2::new(fx(c.ws), fy(r))))
        .collect();
    if env.len() > 1 {
        painter.add(egui::Shape::line(env, Stroke::new(2.4_f32, p.good)));
    }
    // Design point (glides between solutions).
    let now = ui.input(|i| i.time);
    let (tx, ty) = (fx(d.ws) as f64, fy(d.loading) as f64);
    state.dp[0].set(now, theme::DUR, tx);
    state.dp[1].set(now, theme::DUR, ty);
    if state.dp[0].running(now, theme::DUR) || state.dp[1].running(now, theme::DUR) {
        ui.ctx().request_repaint();
    }
    let c = Pos2::new(
        state.dp[0].value(now, theme::DUR) as f32,
        state.dp[1].value(now, theme::DUR) as f32,
    );
    painter.circle_stroke(c, 8.0, Stroke::new(1.5_f32, p.warn.gamma_multiply(0.6)));
    painter.circle_filled(c, 4.5, p.warn);
    let (ws, wu) = units.show(Dim::WingLoading, d.ws);
    painter.text(
        Pos2::new(plot.left() + 8.0, plot.top() + 6.0),
        Align2::LEFT_TOP,
        format!(
            "{} at W/S {} {}",
            loading_text(&s.axis_label, units, d.loading),
            theme::fmt_num(ws),
            wu
        ),
        FontId::proportional(11.5),
        p.dim,
    );
}

fn weight_parts(d: &DesignPoint) -> Vec<(&'static str, f64)> {
    let z = &d.sized;
    let mut v = vec![
        ("Payload", z.payload),
        ("Fuel", z.fuel),
        ("Wing", z.wing),
        ("Engines", z.engine),
        ("Other empty", z.fixed),
    ];
    if z.lift_system > 0.0 {
        v.push(("Lift system", z.lift_system));
    }
    v
}

/// Percentage shares of each part (sums to 100).
pub fn shares(parts: &[f64]) -> Vec<f64> {
    let t: f64 = parts.iter().sum();
    parts
        .iter()
        .map(|x| if t > 0.0 { 100.0 * x / t } else { 0.0 })
        .collect()
}

fn weight_bar(ui: &mut Ui, d: &DesignPoint, units: UnitSystem, p: &Pal) {
    let parts = weight_parts(d);
    let pct = shares(&parts.iter().map(|x| x.1).collect::<Vec<_>>());
    ui.horizontal(|ui| {
        let (v, u) = kpi_text(K_WEIGHT, units, false, d.sized.w0);
        ui.label(RichText::new(format!("{v} {u}")).size(20.0).strong());
        ui.label(RichText::new("takeoff mass").color(p.dim));
    });
    ui.add_space(4.0);
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let mut x = bar.left();
    let n = parts.len();
    for (i, (name, m)) in parts.iter().enumerate() {
        let f = theme::animate_f32(ui.ctx(), ("seg", i), (pct[i] / 100.0) as f32);
        let w = f * bar.width();
        let r = Rect::from_min_size(
            Pos2::new(x, bar.top()),
            vec2((w - 1.5).max(0.0), bar.height()),
        );
        let rad = |on: bool| if on { 7 } else { 1 };
        let cr = CornerRadius {
            nw: rad(i == 0),
            sw: rad(i == 0),
            ne: rad(i == n - 1),
            se: rad(i == n - 1),
        };
        ui.painter().rect_filled(r, cr, theme::series_color(i));
        if w > 38.0 {
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                format!("{:.0}%", pct[i]),
                FontId::proportional(11.5),
                Color32::WHITE,
            );
        }
        let hover = ui.interact(r, Id::new(("seg-hover", i)), Sense::hover());
        hover.on_hover_text(format!(
            "{name}: {} ({:.1}%)",
            units.fmt(Dim::Mass, *m),
            pct[i]
        ));
        x += w;
    }
    ui.add_space(8.0);
    egui::Grid::new("legend")
        .num_columns(4)
        .spacing([10.0, 3.0])
        .show(ui, |ui| {
            for (i, (name, m)) in parts.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().rect_filled(r, 3, theme::series_color(i));
                ui.label(*name);
                ui.label(RichText::new(units.fmt(Dim::Mass, *m)).color(p.dim));
                ui.label(RichText::new(format!("{:.1}%", pct[i])).strong());
                ui.end_row();
            }
        });
}

fn margins_strip(ui: &mut Ui, rows: &[MarginRow], p: &Pal) {
    ui.add_space(4.0);
    let scale = 50.0_f64;
    let label_w = (ui.available_width() * 0.38).min(190.0);
    for (i, r) in rows.iter().enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
        let painter = ui.painter_at(rect);
        let name = if r.ws_limit {
            format!("{} (W/S)", r.name)
        } else {
            r.name.clone()
        };
        let col = if r.active { p.text } else { p.dim };
        painter.text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            ellipsize(&name, label_w, 12.5),
            FontId::proportional(12.5),
            col,
        );
        let track = Rect::from_min_max(
            Pos2::new(rect.left() + label_w + 6.0, rect.center().y - 4.0),
            Pos2::new(rect.right() - 62.0, rect.center().y + 4.0),
        );
        painter.rect_filled(track, 4, p.border.gamma_multiply(0.7));
        match r.pct {
            Some(pct) => {
                let f = theme::animate_f32(
                    ui.ctx(),
                    ("margin", i, r.name.as_str()),
                    (pct / scale).clamp(0.0, 1.0) as f32,
                );
                let fill = Rect::from_min_size(
                    track.min,
                    vec2(
                        (track.width() * f).max(if r.active { 5.0 } else { 0.0 }),
                        track.height(),
                    ),
                );
                painter.rect_filled(
                    fill,
                    4,
                    if r.active {
                        p.accent
                    } else {
                        p.good.gamma_multiply(0.75)
                    },
                );
                painter.text(
                    rect.right_center(),
                    Align2::RIGHT_CENTER,
                    format!("{pct:.1}%"),
                    FontId::proportional(12.5),
                    col,
                );
            }
            None => {
                painter.text(
                    rect.right_center(),
                    Align2::RIGHT_CENTER,
                    "unreachable",
                    FontId::proportional(12.0),
                    p.bad,
                );
            }
        }
        if r.active {
            ui.painter().rect_stroke(
                rect.expand2(vec2(4.0, 0.0)),
                5,
                Stroke::new(1.0_f32, p.accent.gamma_multiply(0.5)),
                StrokeKind::Outside,
            );
        }
    }
}

/// Cheap clip of `s` to roughly `width` px at the given font size.
fn ellipsize(s: &str, width: f32, size: f32) -> String {
    let max = (width / (size * 0.52)).floor() as usize;
    if s.chars().count() <= max.max(4) {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1).max(3)).collect();
        format!("{t}…")
    }
}

/// Most failing checks listed on the Overview card; the rest are summarised in one line.
const MAX_FAILING_SHOWN: usize = 6;

/// Height reserved for the design-checks card (zero when no section has checks).
fn checks_card_height(s: &Solution) -> f32 {
    if s.design_checks.is_empty() {
        return 0.0;
    }
    let t = s.design_checks.tally();
    let fails = t.fail + t.warn;
    let shown = fails.min(MAX_FAILING_SHOWN) + usize::from(fails > MAX_FAILING_SHOWN);
    80.0 + shown as f32 * 36.0
}

fn side_cards(ui: &mut Ui, ctx: &Ctx, s: &Solution, p: &Pal) {
    let u = ctx.units;
    let w = ui.available_width();
    if !s.design_checks.is_empty() {
        let t = s.design_checks.tally();
        let stroke = if t.fail > 0 { p.bad } else { p.warn };
        theme::card_frame(ui.ctx())
            .stroke(if t.fail > 0 || t.warn > 0 {
                Stroke::new(1.0_f32, stroke.gamma_multiply(0.6))
            } else {
                Stroke::new(1.0_f32, p.good.gamma_multiply(0.6))
            })
            .show(ui, |ui| {
                ui.set_width(w - 26.0);
                theme::card_title(ui, "Design checks");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} pass", t.pass)).color(p.good));
                    ui.label(RichText::new(format!("{} warn", t.warn)).color(p.warn));
                    ui.label(RichText::new(format!("{} fail", t.fail)).color(p.bad));
                });
                // Failures first, then warnings, so every non-passing check can be found here.
                let failing: Vec<_> = s
                    .design_checks
                    .failing()
                    .chain(
                        s.design_checks
                            .checks
                            .iter()
                            .filter(|c| c.status == acd_core::checks::CheckStatus::Warn),
                    )
                    .collect();
                for c in failing.iter().take(MAX_FAILING_SHOWN) {
                    let colour = if c.status == acd_core::checks::CheckStatus::Fail {
                        p.bad
                    } else {
                        p.warn
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(acd_core::checks::DesignChecks::line(c)).color(colour),
                        )
                        .wrap(),
                    );
                }
                if failing.len() > MAX_FAILING_SHOWN {
                    ui.label(
                        RichText::new(format!(
                            "and {} more not passing (see the design_checks list in the report)",
                            failing.len() - MAX_FAILING_SHOWN
                        ))
                        .color(p.dim),
                    );
                }
            });
        ui.add_space(GAP - ui.spacing().item_spacing.y);
    }
    if !s.notes.is_empty() {
        theme::card_frame(ui.ctx())
            .stroke(Stroke::new(1.0_f32, p.warn.gamma_multiply(0.6)))
            .show(ui, |ui| {
                ui.set_width(w - 26.0);
                theme::card_title(ui, "Notes and warnings");
                for n in &s.notes {
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(8.0, 16.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.0, p.warn);
                        ui.add(egui::Label::new(RichText::new(n).color(p.text)).wrap());
                    });
                }
            });
        ui.add_space(GAP - ui.spacing().item_spacing.y);
    }
    if ctx.results.len() > 1 {
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(w - 26.0);
            theme::card_title(ui, "Methods compared");
            let base = ctx.results[0].1.design.as_ref().map(|d| d.objective);
            egui::Grid::new("methods")
                .striped(true)
                .num_columns(4)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for h in ["Method", "Objective", "W/S", "vs primary"] {
                        ui.label(RichText::new(h).small().color(p.dim));
                    }
                    ui.end_row();
                    for (i, (m, sol)) in ctx.results.iter().enumerate() {
                        ui.label(RichText::new(m.label()).strong());
                        match &sol.design {
                            Some(d) => {
                                ui.label(u.fmt(Dim::Mass, d.objective));
                                ui.label(u.fmt(Dim::WingLoading, d.ws));
                                match (i, base.and_then(|b| delta(b, d.objective))) {
                                    (0, _) => ui.label(RichText::new("primary").color(p.dim)),
                                    (_, Some(dl)) => {
                                        ui.label(
                                            RichText::new(format!(
                                                "{}{}",
                                                if dl.up { "+" } else { "-" },
                                                delta_text(dl)
                                            ))
                                            .color(if dl.up { p.warn } else { p.good }),
                                        )
                                    }
                                    _ => ui.label(RichText::new("same").color(p.dim)),
                                };
                            }
                            None => {
                                ui.label(RichText::new("no feasible design").color(p.bad));
                                ui.label("");
                                ui.label("");
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    }
    if s.notes.is_empty() && ctx.results.len() <= 1 {
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(w - 26.0);
            theme::card_title(ui, "Status");
            ui.label(
                RichText::new(
                    "No warnings. Overlay more methods in the sidebar to compare them here.",
                )
                .color(p.dim),
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_basics() {
        let d = delta(100.0, 102.5).unwrap();
        assert!(d.up && (d.pct - 2.5).abs() < 1e-9);
        let d = delta(200.0, 150.0).unwrap();
        assert!(!d.up && (d.pct - 25.0).abs() < 1e-9);
        assert!(delta(100.0, 100.01).is_none());
        assert!(delta(0.0, 5.0).is_none());
        assert!(delta(f64::NAN, 5.0).is_none());
        // Negative baselines measure against the magnitude.
        assert!(delta(-10.0, -5.0).unwrap().up);
    }

    #[test]
    fn delta_formatting_and_goodness() {
        assert_eq!(
            delta_text(Delta {
                pct: 2.345,
                up: true
            }),
            "2.35%"
        );
        assert_eq!(
            delta_text(Delta {
                pct: 12.34,
                up: true
            }),
            "12.3%"
        );
        assert_eq!(
            delta_text(Delta {
                pct: 250.0,
                up: false
            }),
            "250%"
        );
        let up = Delta { pct: 1.0, up: true };
        assert_eq!(delta_good(Better::Lower, up), Some(false));
        assert_eq!(delta_good(Better::Higher, up), Some(true));
        assert_eq!(delta_good(Better::Neutral, up), None);
    }

    #[test]
    fn kpi_text_in_both_unit_systems() {
        // 20000 kg takeoff mass.
        assert_eq!(
            kpi_text(K_WEIGHT, UnitSystem::Si, false, 20000.0),
            ("20,000".into(), "kg".into())
        );
        let (v, u) = kpi_text(K_WEIGHT, UnitSystem::Imperial, false, 20000.0);
        assert_eq!((v.as_str(), u.as_str()), ("44,092", "lb"));
        // 3000 N/m2 wing loading.
        assert_eq!(
            kpi_text(K_WS, UnitSystem::Si, false, 3000.0),
            ("3,000".into(), "N/m²".into())
        );
        assert_eq!(
            kpi_text(K_WS, UnitSystem::Imperial, false, 4788.0258).1,
            "psf"
        );
        // Thrust 120 kN versus 26977 lbf; power 1.5 MW versus about 2011 hp.
        assert_eq!(
            kpi_text(K_INSTALLED, UnitSystem::Si, false, 120_000.0),
            ("120.0".into(), "kN".into())
        );
        assert_eq!(
            kpi_text(K_INSTALLED, UnitSystem::Imperial, false, 120_000.0),
            ("26,977".into(), "lbf".into())
        );
        assert_eq!(
            kpi_text(K_INSTALLED, UnitSystem::Si, true, 1.5e6),
            ("1,500".into(), "kW".into())
        );
        assert_eq!(
            kpi_text(K_INSTALLED, UnitSystem::Imperial, true, 1.5e6),
            ("2,012".into(), "hp".into())
        );
        assert_eq!(
            kpi_text(K_LOAD, UnitSystem::Si, false, 0.851),
            ("0.851".into(), String::new())
        );
        assert_eq!(
            kpi_text(K_LOAD, UnitSystem::Si, true, 0.1),
            ("0.100".into(), "W/N".into())
        );
        assert_eq!(
            kpi_text(K_LD, UnitSystem::Si, false, 17.26),
            ("17.3".into(), String::new())
        );
        assert_eq!(
            kpi_text(K_MARGIN, UnitSystem::Imperial, false, 12.34),
            ("12.3".into(), "%".into())
        );
        assert_eq!(kpi_text(K_AREA, UnitSystem::Si, false, 38.44).1, "m²");
        assert_eq!(
            kpi_text(K_AREA, UnitSystem::Imperial, false, 38.44).1,
            "ft²"
        );
    }

    #[test]
    fn columns_and_shares() {
        assert_eq!(kpi_columns(1400.0), 7);
        assert_eq!(kpi_columns(800.0), 4);
        assert_eq!(kpi_columns(450.0), 2);
        assert_eq!(kpi_columns(200.0), 1);
        let s = shares(&[1.0, 1.0, 2.0]);
        assert!((s.iter().sum::<f64>() - 100.0).abs() < 1e-9);
        assert_eq!(s[2], 50.0);
        assert_eq!(shares(&[0.0, 0.0]), vec![0.0, 0.0]);
    }

    #[test]
    fn baseline_survives_drags_but_resets_after_settling() {
        let k = |x: f64| Kpis {
            vals: [Some(x); N_KPI],
        };
        let mut s = State::default();
        s.observe(0.0, k(1.0));
        assert!(s.base.is_none());
        s.observe(5.0, k(2.0));
        assert_eq!(s.base, Some(k(1.0)));
        // Quick follow-ups keep the old baseline.
        s.observe(5.2, k(3.0));
        s.observe(5.4, k(4.0));
        assert_eq!(s.base, Some(k(1.0)));
        // After a pause the last result becomes the baseline.
        s.observe(9.0, k(5.0));
        assert_eq!(s.base, Some(k(4.0)));
        // Identical solution: nothing changes.
        s.observe(20.0, k(5.0));
        assert_eq!(s.base, Some(k(4.0)));
    }

    #[test]
    fn checks_card_height_grows_with_failures_and_caps() {
        use acd_core::checks::{CheckStatus, DesignCheck, DesignChecks};
        let mut s = acd_core::solve(
            &acd_core::Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap(),
        );
        s.design_checks = DesignChecks::default();
        assert_eq!(checks_card_height(&s), 0.0);
        let mk = |st| DesignCheck {
            section: "x".into(),
            name: "n".into(),
            value: Some(1.0),
            lo: None,
            hi: None,
            status: st,
            note: String::new(),
        };
        s.design_checks.checks = vec![mk(CheckStatus::Pass)];
        let base = checks_card_height(&s);
        s.design_checks.checks.push(mk(CheckStatus::Fail));
        assert!(checks_card_height(&s) > base);
        s.design_checks.checks = (0..20).map(|_| mk(CheckStatus::Fail)).collect();
        let capped = checks_card_height(&s);
        s.design_checks.checks.push(mk(CheckStatus::Fail));
        assert_eq!(checks_card_height(&s), capped);
    }

    #[test]
    fn ellipsize_clips() {
        assert_eq!(ellipsize("short", 200.0, 12.0), "short");
        assert!(ellipsize("a very long constraint name indeed", 60.0, 12.0).ends_with('…'));
    }
}
