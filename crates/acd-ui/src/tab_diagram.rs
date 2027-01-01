//! Constraint diagram and weight-buildup tabs. Owned by the overview/theme developer.

use crate::{tab_fleet, theme};
use acd_core::methods::Method;
use acd_core::units::{Dim, UnitSystem};
use acd_core::Solution;
use eframe::egui::{self, Color32};
use egui_plot::{Line, LineStyle, PlotPoints, Points, VLine};

pub fn diagram(
    ui: &mut egui::Ui,
    results: &[(Method, Solution)],
    u: UnitSystem,
    fleet: &mut tab_fleet::State,
    highlight: Option<&str>,
    height: Option<f32>,
) {
    // Power loading is stored in W/N; show it in the project's units (the thrust ratio has none).
    let ky = results
        .first()
        .map_or(1.0, |(_, s)| loading_factor(&s.axis_label, u));
    let converted;
    let results = if ky == 1.0 {
        results
    } else {
        converted = in_hp_per_lbf(results, ky);
        &converted[..]
    };
    let Some((_, s0)) = results.first() else {
        return;
    };
    let p = theme::pal(ui.ctx());
    theme::caption(
        ui,
        "Each curve is the thrust (or power) loading a requirement needs at that wing loading. Everything above the thick envelope is feasible; the dot is the lightest design on it.",
        "diagram.reading",
    );
    let k = u.show(Dim::WingLoading, 1.0).0;
    let (_, unit) = u.show(Dim::WingLoading, 1.0);
    let power_axis = s0.axis_label.starts_with("P/W");
    tab_fleet::overlay_bar(fleet, ui, power_axis);
    // Keep the history inside the window the curves already fill, so it never rescales the plot.
    let x_max = s0.curve.last().map_or(f64::MAX, |c| c.ws * k);
    let y_max = s0
        .curve
        .iter()
        .flat_map(|c| c.per_constraint.iter().flatten().copied().chain(c.required))
        .fold(0.0_f64, f64::max);
    let mut hist = tab_fleet::overlay_points(fleet, power_axis, k, x_max, y_max.max(1e-9) / ky);
    for q in &mut hist {
        q.2 *= ky;
    }
    let hist_class = tab_fleet::overlay_class_of(fleet, power_axis);
    let hist_total = tab_fleet::overlay_total(fleet, power_axis);
    let mut hovered: Option<&acd_fleet::Aircraft> = None;
    // Uncertainty overlay: 5 to 95 % band of the envelope and the tested design's feasibility.
    let unc = crate::tab_uncertainty::last_study();
    let unc_id = egui::Id::new("diagram_uncertainty_band");
    let mut unc_on = ui
        .ctx()
        .data_mut(|d| d.get_persisted::<bool>(unc_id))
        .unwrap_or(false);
    ui.horizontal(|ui| {
        ui.add_enabled(unc.is_some(), egui::Checkbox::new(&mut unc_on, "Uncertainty band"))
            .on_hover_text(match &unc {
                Some(st) => format!("5 to 95 % envelope of the last uncertainty study ({} samples) and the feasibility of its tested design", st.samples),
                None => "Run a study on the Uncertainty tab first".to_string(),
            });
        crate::help::tip(ui, "uncertainty.overview");
    });
    ui.ctx().data_mut(|d| d.insert_persisted(unc_id, unc_on));
    // Touch: no hover tooltips, so a tap picks the nearest curve point and shows it in a readout.
    let touch = crate::touch::is_touch();
    let pick_id = egui::Id::new("diagram-pick");
    let picked: Option<Pick> = ui.data(|d| d.get_temp(pick_id));
    if touch {
        let text = match &picked {
            Some(p) => p.text.clone(),
            None => "Tap the plot to read a value. Pinch to zoom, drag or two-finger drag to pan, double-tap to reset.".into(),
        };
        ui.label(egui::RichText::new(text).strong());
    }
    let mut chips: Vec<(String, Color32)> = s0
        .constraint_names
        .iter()
        .enumerate()
        .map(|(i, n)| (legend_name(n).to_string(), theme::series_color(i)))
        .collect();
    chips.push(("feasible above".into(), p.good));
    chips.push(("design point".into(), p.warn));
    // Wing-loading limits (stall, landing) are vertical lines; they need names too.
    let ws_end = s0.curve.last().map_or(f64::MAX, |c| c.ws);
    let limits: Vec<(&str, f64, Color32)> = s0
        .wing_loading_limits
        .iter()
        .filter(|(_, l)| *l <= ws_end * 1.0001)
        .enumerate()
        .map(|(i, (n, l))| {
            (
                n.as_str(),
                *l,
                theme::series_color(s0.constraint_names.len() + i),
            )
        })
        .collect();
    chips.extend(
        limits
            .iter()
            .map(|(n, _, c)| (format!("{} (vertical)", legend_name(n)), *c)),
    );
    theme::legend_row(ui, &chips);
    ui.add_space(4.0);
    let plot_resp = theme::plot_scope(ui, |ui| {
        let mut plot = crate::touch::plot_nav(crate::theme::gplot("diagram"), ui.ctx(), false);
        if let Some(h) = height {
            plot = plot.height(h);
        }
        plot.x_axis_label(crate::notation::widget_text(ui, &format!("W/S ({unit})")))
            .y_axis_label(crate::notation::widget_text(ui, &s0.axis_label))
            .include_y(0.0)
            .show(ui, |pu| {
                crate::touch::plot_pan(pu);
                if let Some(p) = &picked {
                    pu.points(
                        Points::new("", vec![[p.x, p.y]])
                            .radius(10.0_f32)
                            .filled(false)
                            .color(Color32::from_rgb(255, 220, 0)),
                    );
                }
                if let (true, Some(st)) = (unc_on, &unc) {
                    crate::tab_uncertainty::draw_band(pu, st, k, ky, p.accent);
                    pu.points(
                        Points::new(
                            format!(
                                "tested design: {:.0} % feasible",
                                st.fixed.p_feasible * 100.0
                            ),
                            vec![[st.fixed.ws * k, st.fixed.loading * ky]],
                        )
                        .shape(egui_plot::MarkerShape::Diamond)
                        .radius(8.0_f32)
                        .color(Color32::WHITE),
                    );
                }
                for (mi, (m, s)) in results.iter().enumerate() {
                    let tag = if mi == 0 {
                        String::new()
                    } else {
                        format!(" [{}]", m.label())
                    };
                    for (i, name) in s.constraint_names.iter().enumerate() {
                        let pts: Vec<[f64; 2]> = s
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
                        let mut l =
                            Line::new(format!("{}{tag}", legend_name(name)), PlotPoints::from(pts))
                                .color(theme::series_color(i))
                                .style(theme::series_style(i))
                                .width(if mi == 0 && highlight == Some(name.as_str()) {
                                    4.5_f32
                                } else {
                                    1.6_f32
                                });
                        if mi > 0 {
                            l = l.style(LineStyle::dashed_dense());
                        }
                        pu.line(l);
                    }
                    let env: Vec<[f64; 2]> = s
                        .curve
                        .iter()
                        .filter_map(|c| c.required.map(|v| [c.ws * k, v]))
                        .collect();
                    let mut l = Line::new(format!("feasible above{tag}"), PlotPoints::from(env))
                        .width(if mi == 0 { 3.0_f32 } else { 2.0_f32 })
                        .color(if mi == 0 { p.good } else { p.dim });
                    if mi > 0 {
                        l = l.style(LineStyle::dashed_loose());
                    }
                    pu.line(l);
                    if mi == 0 {
                        for &(name, lim, color) in &limits {
                            pu.vline(
                                VLine::new(legend_name(name), lim * k)
                                    .color(color)
                                    .width(2.0_f32)
                                    .style(LineStyle::dashed_dense()),
                            );
                        }
                    }
                    if mi == 0 {
                        hovered = tab_fleet::draw_overlay(pu, &hist, hist_class, hist_total);
                    }
                    if let Some(d) = &s.design {
                        pu.points(
                            Points::new(format!("design point{tag}"), vec![[d.ws * k, d.loading]])
                                .radius(if mi == 0 { 7.0_f32 } else { 5.0_f32 })
                                .color(if mi == 0 { p.warn } else { Color32::LIGHT_GRAY }),
                        );
                    }
                }
            })
    });
    if let Some((_, s)) = results.first() {
        crate::plotshell::bar(ui, "constraint-diagram", plot_resp.response.rect, || {
            let mut out = crate::plotshell::csv_row(
                &std::iter::once(format!("W/S ({unit})"))
                    .chain(s.constraint_names.iter().cloned())
                    .chain(std::iter::once(format!("envelope ({})", s.axis_label)))
                    .collect::<Vec<_>>(),
            );
            for c in &s.curve {
                let mut row = vec![format!("{}", c.ws * k)];
                for i in 0..s.constraint_names.len() {
                    row.push(
                        c.per_constraint
                            .get(i)
                            .copied()
                            .flatten()
                            .map_or(String::new(), |v| format!("{v}")),
                    );
                }
                row.push(c.required.map_or(String::new(), |v| format!("{v}")));
                out.push_str(&crate::plotshell::csv_row(&row));
            }
            out
        });
    }
    if let Some(a) = hovered {
        plot_resp
            .response
            .clone()
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_ui_at_pointer(|ui| tab_fleet::overlay_tip(ui, a, u));
    }
    if touch && plot_resp.response.clicked() {
        if let Some(pos) = plot_resp.response.interact_pointer_pos() {
            let mut best: Option<(f32, Pick)> = None;
            let mut consider = |x: f64, y: f64, text: String| {
                let d = plot_resp
                    .transform
                    .position_from_point(&egui_plot::PlotPoint::new(x, y))
                    .distance(pos);
                if d <= crate::touch::pick_radius() * 2.5 && best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((d, Pick { x, y, text }));
                }
            };
            for (mi, (m, s)) in results.iter().enumerate() {
                let tag = if mi == 0 {
                    String::new()
                } else {
                    format!(" [{}]", m.label())
                };
                for (i, name) in s.constraint_names.iter().enumerate() {
                    for c in &s.curve {
                        if let Some(v) = c.per_constraint.get(i).copied().flatten() {
                            consider(
                                c.ws * k,
                                v,
                                format!(
                                    "{name}{tag}: W/S {:.1} {unit}, {} {:.4}",
                                    c.ws * k,
                                    s.axis_label,
                                    v
                                ),
                            );
                        }
                    }
                }
                for c in &s.curve {
                    if let Some(v) = c.required {
                        consider(
                            c.ws * k,
                            v,
                            format!(
                                "Feasible above{tag}: W/S {:.1} {unit}, {} {:.4}",
                                c.ws * k,
                                s.axis_label,
                                v
                            ),
                        );
                    }
                }
                if let Some(d) = &s.design {
                    consider(
                        d.ws * k,
                        d.loading,
                        format!(
                            "Design point{tag}: W/S {:.1} {unit}, {} {:.4}, min {} {}",
                            d.ws * k,
                            s.axis_label,
                            d.loading,
                            s.objective_label,
                            u.fmt(Dim::Mass, d.objective)
                        ),
                    );
                }
            }
            let new_pick = best.map(|b| b.1);
            ui.data_mut(|d| match &new_pick {
                Some(p) => d.insert_temp(pick_id, p.clone()),
                None => {
                    d.remove::<Pick>(pick_id);
                }
            });
        }
    }
}

/// A class's starting requirements are named "... (typical, no source)". The overview and editor warn
/// about them, so the legend leaves the tag off.
fn legend_name(name: &str) -> &str {
    name.strip_suffix(" (typical, no source)").unwrap_or(name)
}

/// Factor from the solver's loading to the one shown: W/N becomes hp/lbf in US units.
pub(crate) const HP_PER_LBF_PER_W_PER_N: f64 = 0.005_965_2;
/// 1 kg/m2 in lb/ft2.
pub(crate) const LB_FT2_PER_KG_M2: f64 = 0.204_816_143_6;

/// The loading factor and axis label to show for a solver axis label.
pub(crate) fn shown_loading(axis: &str, u: UnitSystem) -> (f64, &str) {
    let k = loading_factor(axis, u);
    if k == 1.0 {
        (1.0, axis)
    } else {
        (k, "P/W (hp/lbf)")
    }
}

/// `s` with its power loadings in the display units (unchanged, and not copied, when they already are).
pub(crate) fn shown_solution(s: &Solution, u: UnitSystem) -> std::borrow::Cow<'_, Solution> {
    let k = loading_factor(&s.axis_label, u);
    if k == 1.0 {
        std::borrow::Cow::Borrowed(s)
    } else {
        std::borrow::Cow::Owned(scaled_loadings(s.clone(), k))
    }
}

fn scaled_loadings(mut s: Solution, k: f64) -> Solution {
    s.axis_label = "P/W (hp/lbf)".into();
    for c in &mut s.curve {
        c.required = c.required.map(|v| v * k);
        for v in c.per_constraint.iter_mut() {
            *v = v.map(|v| v * k);
        }
    }
    for v in &mut s.surface.loading {
        *v *= k;
    }
    if let Some(d) = &mut s.design {
        d.loading *= k;
    }
    s
}

pub(crate) fn loading_factor(axis_label: &str, u: UnitSystem) -> f64 {
    if axis_label.starts_with("P/W") && u == UnitSystem::Imperial {
        HP_PER_LBF_PER_W_PER_N
    } else {
        1.0
    }
}

/// A copy of the solutions with every power loading scaled by `ky` and the axis relabelled.
fn in_hp_per_lbf(results: &[(Method, Solution)], ky: f64) -> Vec<(Method, Solution)> {
    results
        .iter()
        .map(|(m, s)| (*m, scaled_loadings(s.clone(), ky)))
        .collect()
}

#[derive(Clone)]
struct Pick {
    x: f64,
    y: f64,
    text: String,
}

pub fn buildup(
    ui: &mut egui::Ui,
    results: &[(Method, Solution)],
    u: UnitSystem,
    fleet: &mut tab_fleet::State,
) {
    let Some((_, s)) = results.first() else {
        return;
    };
    let p = theme::pal(ui.ctx());
    let (lk, loading_label) = shown_loading(&s.axis_label, u);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        theme::caption(ui, "Where the takeoff mass goes at the design point, and how much slack every requirement has there.", "buildup.reading");
        for n in &s.notes {
            ui.colored_label(p.warn, n);
        }
        let Some(d) = &s.design else {
            ui.horizontal(|ui| {
                ui.label("No feasible design point. Relax a constraint or widen the sweep.");
                crate::help::link(ui, "errors.infeasible", "What does this mean?");
            });
            return;
        };
        let s_ = &d.sized;
        let mut items: Vec<(&str, f64)> = vec![("Payload", s_.payload), ("Fuel", s_.fuel), ("Wing", s_.wing), ("Engines", s_.engine), ("Other empty", s_.fixed)];
        if s_.lift_system > 0.0 {
            items.push(("Lift system", s_.lift_system));
        }
        let total: f64 = items.iter().map(|x| x.1).sum::<f64>().max(1e-9);
        let cols = [p.accent, p.warn, p.good, p.bad, p.dim, p.accent];
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::card_title(ui, &format!("Minimum {}: {}", s.objective_label, u.fmt(Dim::Mass, d.objective)));
            ui.label(format!(
                "W/S {} | {} {:.3} | wing area {} | active: {}",
                u.fmt(Dim::WingLoading, d.ws),
                loading_label,
                d.loading * lk,
                u.fmt(Dim::Area, d.wing_area),
                d.active.join(", ")
            ));
            ui.add_space(6.0);
            // Stacked bar of the whole takeoff mass.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::hover());
            let mut x = rect.left();
            for (i, (_, v)) in items.iter().enumerate() {
                let w = rect.width() * (*v / total) as f32;
                ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, rect.height())), 3.0, cols[i % cols.len()]);
                x += w;
            }
            ui.add_space(8.0);
            egui::Grid::new("dp").num_columns(4).spacing([16.0, 8.0]).show(ui, |ui| {
                for (i, (n, v)) in items.iter().enumerate() {
                    ui.colored_label(cols[i % cols.len()], "\u{25A0}");
                    ui.label(*n);
                    ui.label(egui::RichText::new(u.fmt(Dim::Mass, *v)).strong());
                    let (r, _) = ui.allocate_exact_size(egui::vec2(220.0, 12.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 3.0, p.dim.gamma_multiply(0.2));
                    let f = (*v / total) as f32;
                    ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * f, r.height())), 3.0, cols[i % cols.len()]);
                    ui.painter().text(egui::pos2(r.right() + 6.0, r.center().y), egui::Align2::LEFT_CENTER, format!("{:.1}%", 100.0 * f), egui::FontId::proportional(12.0), p.dim);
                    ui.end_row();
                }
            });
        });
        if let Some(b) = &s.component_weights {
            ui.add_space(8.0);
            component_card(ui, b, d.sized.empty, &p);
        }
        if let Some(st) = &s.stability {
            ui.add_space(8.0);
            stability_card(ui, st, u, &p);
        }
        ui.add_space(8.0);
        tab_fleet::buildup_card(fleet, ui, s, u);
        ui.add_space(8.0);
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::card_title(ui, "Constraint margins at the design point");
            egui::Grid::new("margins").num_columns(3).spacing([16.0, 6.0]).show(ui, |ui| {
                for (n, v) in &d.per_constraint {
                    ui.label(n);
                    match v {
                        Some(v) => {
                            let m = 100.0 * (d.loading - v) / d.loading;
                            let (r, _) = ui.allocate_exact_size(egui::vec2(220.0, 12.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 3.0, p.dim.gamma_multiply(0.2));
                            let f = (v / d.loading).clamp(0.0, 1.0) as f32;
                            let c = if m < 1.0 { p.warn } else { p.good };
                            ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * f, r.height())), 3.0, c);
                            ui.label(format!("needs {:.3} ({m:+.1}% margin)", v * lk));
                        }
                        None => {
                            ui.label("");
                            ui.colored_label(p.bad, "unreachable");
                        }
                    }
                    ui.end_row();
                }
            });
        });
        if results.len() > 1 {
            ui.add_space(8.0);
            theme::card_frame(ui.ctx()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                theme::card_title(ui, "Methods compared");
                let base = results.first().and_then(|(_, s)| s.design.as_ref()).map(|d| d.objective);
                let max = results.iter().filter_map(|(_, s)| s.design.as_ref()).map(|d| d.objective).fold(1e-9, f64::max);
                egui::Grid::new("methods_cmp").striped(true).num_columns(6).spacing([14.0, 6.0]).show(ui, |ui| {
                    for h in ["Method", "Objective", "", "vs primary", "W/S", loading_label] {
                        ui.label(egui::RichText::new(h).color(p.dim));
                    }
                    ui.end_row();
                    for (m, s) in results {
                        ui.label(m.label());
                        match &s.design {
                            Some(d) => {
                                ui.label(egui::RichText::new(u.fmt(Dim::Mass, d.objective)).strong());
                                let (r, _) = ui.allocate_exact_size(egui::vec2(160.0, 12.0), egui::Sense::hover());
                                ui.painter().rect_filled(r, 3.0, p.dim.gamma_multiply(0.2));
                                let f = (d.objective / max) as f32;
                                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * f, r.height())), 3.0, p.accent);
                                match base {
                                    Some(b0) if b0 > 0.0 => ui.label(format!("{:+.1}%", 100.0 * (d.objective - b0) / b0)),
                                    _ => ui.label(""),
                                };
                                ui.label(u.fmt(Dim::WingLoading, d.ws));
                                ui.label(format!("{:.3}", d.loading * lk));
                            }
                            None => {
                                ui.colored_label(p.bad, "no feasible design");
                                for _ in 0..4 {
                                    ui.label("");
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
            });
        }
    });
}

/// Grouped component weight table with horizontal share bars (lb, the books' unit).
fn component_card(
    ui: &mut egui::Ui,
    b: &acd_core::component_weights::Buildup,
    empty_kg: f64,
    p: &theme::Pal,
) {
    let total = b.total_lb().max(1e-9);
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, &format!("Component weight buildup ({})", b.method));
        theme::caption(
            ui,
            "Class II component lines; reported only, not used in sizing.",
            "buildup.components",
        );
        egui::Grid::new("components")
            .num_columns(4)
            .spacing([16.0, 5.0])
            .show(ui, |ui| {
                for g in b.grouped() {
                    ui.label(egui::RichText::new(g.label).strong());
                    ui.label(egui::RichText::new(format!("{:.1} lb", g.lb)).strong());
                    bar(ui, (g.lb / total) as f32, p.accent, p);
                    ui.label(egui::RichText::new(format!("{:.1}%", g.pct)).strong());
                    ui.end_row();
                    for c in g.rows {
                        ui.label(format!("   {}", c.name)).on_hover_text(&c.source);
                        ui.label(format!("{:.1} lb", c.lb));
                        bar(ui, (c.lb / total).clamp(0.0, 1.0) as f32, p.dim, p);
                        ui.label(format!("{:.1}%", 100.0 * c.lb / total));
                        ui.end_row();
                    }
                }
                ui.label(egui::RichText::new("Total").strong());
                ui.label(egui::RichText::new(format!("{total:.1} lb")).strong());
                ui.end_row();
            });
        let e = empty_kg / 0.453_592_37;
        if e > 0.0 {
            ui.add_space(4.0);
            ui.label(format!(
                "Sized empty weight {e:.1} lb: the buildup is {:+.1}% of it.",
                100.0 * (total / e - 1.0)
            ));
        }
    });
}

/// Static stability card: tail sizing, neutral point, margin, derivatives and range checks.
fn stability_card(
    ui: &mut egui::Ui,
    s: &acd_core::stability::StabilityReport,
    u: UnitSystem,
    p: &theme::Pal,
) {
    let area = |m2: f64| {
        let (v, unit) = u.show(Dim::Area, m2);
        format!("{v:.2} {unit}")
    };
    use acd_core::stability::Status;
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, "Static stability (design level)");
        theme::caption(
            ui,
            "Power-off estimate from the sized wing area; the AVL tool gives a vortex-lattice check.",
            "buildup.stability",
        );
        egui::Grid::new("stability").num_columns(2).spacing([16.0, 5.0]).show(ui, |ui| {
            let mut row = |k: &str, v: String| {
                ui.label(k);
                ui.label(v);
                ui.end_row();
            };
            row("Horizontal tail", format!("{} (Vh {:.2})", area(s.htail_area), s.htail_volume));
            row("Vertical tail", format!("{} (Vv {:.3})", area(s.vtail_area), s.vtail_volume));
            row("Neutral point", format!("{:.1}% MAC", 100.0 * s.neutral_point_mac));
            row("CG", format!("{:.1}% MAC", 100.0 * s.cg_mac));
            row("Static margin", format!("{:.1}% MAC", 100.0 * s.static_margin));
            row("Aft CG limit", format!("{:.1}% MAC", 100.0 * s.aft_cg_limit_mac));
            row("Cm_alpha / Cn_beta / Cl_beta", format!("{:.3} / {:.3} / {:.3} per rad", s.cm_alpha, s.cn_beta, s.cl_beta));
            row("Aileron (both)", format!("{}, chord ratio {:.2}", area(s.aileron_area), s.aileron_chord_ratio));
            row("Elevator", format!("{}, chord ratio {:.2}", area(s.elevator_area), s.elevator_chord_ratio));
            row("Rudder", format!("{}, chord ratio {:.2}", area(s.rudder_area), s.rudder_chord_ratio));
            row("Helix angle pb/2V", format!("{:.3} rad", s.helix_angle));
            row("Rudder, 11.5 deg crosswind", format!("{:.1} deg", s.rudder_crosswind_deg));
            if let Some(d) = s.rudder_engine_out_deg {
                row("Rudder, engine out", format!("{d:.1} deg"));
            }
        });
        if let Some(v) = &s.vlm {
            ui.add_space(6.0);
            theme::card_title(ui, "Vortex-lattice cross-check");
            theme::caption(
                ui,
                "Native VLM of the sized wing, tail and fin: lifting surfaces only (no fuselage). The fin includes the end-plate effect of the tail.",
                "buildup.stability",
            );
            egui::Grid::new("stability_vlm").num_columns(3).spacing([16.0, 5.0]).show(ui, |ui| {
                let mut row = |k: &str, a: String, b: String| {
                    ui.label(k);
                    ui.label(a);
                    ui.label(egui::RichText::new(b).weak());
                    ui.end_row();
                };
                row("", "VLM".into(), "handbook".into());
                row("Neutral point", format!("{:.1}% MAC", 100.0 * v.neutral_point_mac), format!("{:.1}% MAC", 100.0 * v.handbook_np_surfaces_mac));
                row("Static margin", format!("{:.1}% MAC", 100.0 * v.static_margin), "-".into());
                row("CL_alpha / Cm_alpha", format!("{:.2} / {:.3}", v.cl_alpha, v.cm_alpha), format!("{:.2}", s.cl_alpha_total));
                row("Cn_beta (fin)", format!("{:.3}", v.cn_beta), format!("{:.3}", v.handbook_cn_beta_fin));
                row("Cl_beta / CY_beta", format!("{:.3} / {:.3}", v.cl_beta, v.cy_beta), "-".into());
            });
        }
        ui.add_space(4.0);
        for c in &s.checks {
            let (mark, col) = match c.status {
                Status::Ok => ("ok", p.accent),
                Status::Warn => ("outside typical range", egui::Color32::from_rgb(230, 170, 40)),
                Status::Fail => ("FAIL", egui::Color32::from_rgb(220, 80, 80)),
            };
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(mark).color(col).strong());
                ui.label(format!("{}: {:.3}", c.name, c.value)).on_hover_text(&c.note);
            });
        }
    });
}

fn bar(ui: &mut egui::Ui, f: f32, c: egui::Color32, p: &theme::Pal) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(220.0, 12.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 3.0, p.dim.gamma_multiply(0.2));
    ui.painter().rect_filled(
        egui::Rect::from_min_size(r.min, egui::vec2(r.width() * f.clamp(0.0, 1.0), r.height())),
        3.0,
        c,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_propeller_solution_is_shown_in_hp_per_lbf_only_in_us_units() {
        let p = acd_core::Project::from_toml(include_str!("../../../examples/c172.toml")).unwrap();
        let s = acd_core::solve(&p);
        assert!(matches!(
            shown_solution(&s, UnitSystem::Si),
            std::borrow::Cow::Borrowed(_)
        ));
        let us = shown_solution(&s, UnitSystem::Imperial);
        assert_eq!(us.axis_label, "P/W (hp/lbf)");
        let (a, b) = (
            s.design.as_ref().unwrap().loading,
            us.design.as_ref().unwrap().loading,
        );
        assert!((b - a * HP_PER_LBF_PER_W_PER_N).abs() < 1e-12);
        assert!((us.surface.loading[0] - s.surface.loading[0] * 0.005_965_2).abs() < 1e-12);
    }

    #[test]
    fn power_loading_follows_the_units_and_thrust_ratio_does_not() {
        assert!((loading_factor("P/W (W/N)", UnitSystem::Imperial) - 0.005_965_2).abs() < 1e-12);
        assert_eq!(loading_factor("P/W (W/N)", UnitSystem::Si), 1.0);
        assert_eq!(loading_factor("T/W", UnitSystem::Imperial), 1.0);
    }
}
