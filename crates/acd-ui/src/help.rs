//! In-app help: `?` tips next to controls, a searchable guide window and a first-run tour.
//! Owned by the help developer. Keep this public API stable; main.rs and the other tabs call it.
//!
//! Content lives in `help/content.rs` (static table keyed by topic string) and the tour in
//! `help/tour.rs`.
#![allow(dead_code)] // public API is consumed by other tabs as they adopt it

pub(crate) mod content;
mod tour;

use content::{Topic, TOPICS};
use eframe::egui::{self, Color32, RichText};

const REPO_DOCS: &str = "https://github.com/BennyGodwinM/AVIDES/blob/main/docs/";
const FADE: f32 = 0.12;

/// Per-user config folder (shared with the tour marker and the Learn tab's progress file).
pub fn config_dir() -> Option<std::path::PathBuf> {
    tour::config_dir()
}

/// Look up a topic by key.
pub fn topic(key: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|t| t.key == key)
}

/// All topics matching `query` (case-insensitive, every word must match), best first.
/// An empty query returns everything in table order.
pub fn search(query: &str) -> Vec<&'static Topic> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.is_empty() {
        return TOPICS.iter().collect();
    }
    let mut scored: Vec<(u32, usize, &'static Topic)> = Vec::new();
    for (i, t) in TOPICS.iter().enumerate() {
        let title = t.title.to_lowercase();
        let key = t.key.to_lowercase();
        let summary = t.summary.to_lowercase();
        let body = format!(
            "{} {} {} {} {} {}",
            t.equation,
            t.typical,
            t.effect,
            t.pitfalls,
            t.source,
            t.symbols
                .iter()
                .map(|(a, b)| format!("{a} {b}"))
                .collect::<Vec<_>>()
                .join(" ")
        )
        .to_lowercase();
        let mut score = 0;
        let mut all = true;
        for w in &words {
            let s = if title.contains(w.as_str()) {
                8
            } else if key.contains(w.as_str()) {
                5
            } else if summary.contains(w.as_str()) {
                3
            } else if body.contains(w.as_str()) {
                1
            } else {
                0
            };
            if s == 0 {
                all = false;
                break;
            }
            score += s;
        }
        if all {
            scored.push((score, i, t));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, t)| t).collect()
}

fn request_id() -> egui::Id {
    egui::Id::new("acd_help_open_request")
}

/// Small `?` button; hovering shows the short text for `topic`, clicking opens the guide on it.
/// Unknown topics render nothing so call sites never break.
pub fn tip(ui: &mut egui::Ui, key: &str) {
    let Some(t) = topic(key) else { return };
    let text = RichText::new("?").small().weak();
    let resp = ui
        .add(
            egui::Button::new(text)
                .small()
                .frame(false)
                .min_size(egui::vec2(16.0, 16.0)),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            ui.set_max_width(320.0);
            ui.label(RichText::new(t.title).strong());
            ui.label(t.summary);
            ui.label(RichText::new("Click for details").weak().small());
        });
    if resp.clicked() {
        ui.ctx()
            .data_mut(|d| d.insert_temp(request_id(), key.to_string()));
        ui.ctx().request_repaint();
    }
}

/// Ask the guide to open `key` on the next frame.
pub fn request(ctx: &egui::Context, key: &str) {
    ctx.data_mut(|d| d.insert_temp(request_id(), key.to_string()));
    ctx.request_repaint();
}

/// The help topic for what the person is looking at: the tab's own reading guide, else the workflow.
pub fn topic_for_tab(tab: crate::Tab) -> &'static str {
    use crate::Tab;
    match tab {
        Tab::Diagram => "diagram.reading",
        Tab::Surface => "surface.reading",
        Tab::Buildup => "buildup.reading",
        Tab::Overview => "overview.design_checks",
        Tab::Requirements => "constraint.requirements_browser",
        Tab::Brief => "brief.overview",
        Tab::Layout => "layout.placement",
        Tab::Vtol => "vtol.reading",
        _ => "guide.workflow",
    }
}

/// A small text link that opens a help topic.
pub fn link(ui: &mut egui::Ui, key: &str, text: &str) {
    let Some(t) = topic(key) else { return };
    let resp = ui
        .add(egui::Button::new(RichText::new(text).small().underline()).frame(false))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t.summary);
    if resp.clicked() {
        ui.ctx()
            .data_mut(|d| d.insert_temp(request_id(), key.to_string()));
        ui.ctx().request_repaint();
    }
}

/// Label followed by a `?` tip, for form rows.
pub fn labelled(ui: &mut egui::Ui, text: &str, topic: &str) {
    crate::notation::label(ui, text);
    tip(ui, topic);
}

pub struct State {
    pub open: bool,
    pub topic: Option<String>,
    search: String,
    history: Vec<String>,
    /// Current tour step, or `None` when the tour is not showing.
    tour: Option<usize>,
    tour_dont_show: bool,
    scroll_to_top: bool,
}

impl Default for State {
    fn default() -> Self {
        let env = std::env::var("ACD_UI_GUIDE").ok().filter(|s| !s.is_empty());
        let mut s = State {
            open: false,
            topic: None,
            search: String::new(),
            history: Vec::new(),
            tour: None,
            tour_dont_show: false,
            scroll_to_top: false,
        };
        match env.as_deref() {
            Some("tour") => s.tour = Some(0),
            Some(key) => open(&mut s, key),
            None => {
                if !tour::is_dismissed() && std::env::var_os("ACD_UI_SELFTEST").is_none() {
                    s.tour = Some(0);
                }
            }
        }
        s
    }
}

/// Request that the guide opens on `topic`.
/// Hold the Quick tour back (the start screen is up); returns the step to restore later.
pub fn take_tour(state: &mut State) -> Option<usize> {
    state.tour.take()
}

/// Show the Quick tour from `step` (used when the start screen closes, and by its replay button).
pub fn set_tour(state: &mut State, step: Option<usize>) {
    state.tour = step;
}

pub fn open(state: &mut State, topic: &str) {
    state.open = true;
    if state.topic.as_deref() != Some(topic) {
        if let Some(prev) = state.topic.take() {
            if state.history.last() != Some(&prev) {
                state.history.push(prev);
            }
        }
        state.topic = Some(topic.to_string());
        state.scroll_to_top = true;
    }
}

/// Draw the guide window (when open) and the first-run tour. Call once per frame from the shell.
pub fn show_guide(ctx: &egui::Context, state: &mut State) {
    if let Some(key) = ctx.data_mut(|d| d.remove_temp::<String>(request_id())) {
        open(state, &key);
    }
    let t = ctx.animate_bool_with_time(egui::Id::new("acd_guide_fade"), state.open, FADE);
    if t <= 0.0 {
        return;
    }
    let mut keep_open = state.open;
    let frame = egui::Frame::window(&ctx.style()).multiply_with_opacity(t);
    egui::Window::new("Guide")
        .id(egui::Id::new("acd_guide_window"))
        .open(&mut keep_open)
        .frame(frame)
        .default_size([
            860.0_f32.min(ctx.content_rect().width() - 16.0),
            540.0_f32.min(ctx.content_rect().height() - 16.0),
        ])
        .min_size([
            520.0_f32.min(ctx.content_rect().width() - 16.0),
            320.0_f32.min(ctx.content_rect().height() - 16.0),
        ])
        .constrain(true)
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.set_opacity(t);
            guide_ui(ui, state);
        });
    if state.open && !keep_open {
        state.open = false;
    }
}

fn guide_ui(ui: &mut egui::Ui, state: &mut State) {
    let current = state
        .topic
        .clone()
        .unwrap_or_else(|| "guide.workflow".to_string());
    let mut goto: Option<String> = None;
    let mut back = false;

    ui.horizontal(|ui| {
        ui.add_enabled_ui(!state.history.is_empty(), |ui| {
            if ui.button("< Back").clicked() {
                back = true;
            }
        });
        ui.label("Search");
        crate::controls::underlined(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.search)
                    .hint_text("equation, symbol, constraint...")
                    .desired_width(240.0)
                    .frame(false),
            )
        });
        if !state.search.is_empty() && ui.small_button("Clear").clicked() {
            state.search.clear();
        }
        if ui.button("Quick tour").clicked() {
            state.tour = Some(0);
        }
    });
    ui.separator();

    // Fixed-size columns, not panels: a panel inside a resizable window re-measures its frame every
    // frame, and on fractional display scaling (Windows 125%/150%) the window crept downward.
    let compact = ui.ctx().content_rect().width() < 600.0;
    let list_w = if compact { 130.0 } else { 250.0 };
    let h = (ui.available_height() - 20.0).floor().max(120.0);
    let detail_w = (ui.available_width() - list_w - ui.spacing().item_spacing.x * 2.0 - 1.0)
        .floor()
        .max(120.0);
    ui.allocate_ui(egui::vec2(ui.available_width(), h), |ui| {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(list_w, h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("acd_guide_list_scroll")
                        .max_height(h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let hits = search(&state.search);
                            if hits.is_empty() {
                                ui.weak("No topics match.");
                            }
                            let searching = !state.search.trim().is_empty();
                            if searching {
                                for t in &hits {
                                    if ui
                                        .selectable_label(t.key == current, t.title)
                                        .on_hover_text(t.summary)
                                        .clicked()
                                    {
                                        goto = Some(t.key.to_string());
                                    }
                                }
                            } else {
                                for g in content::GROUPS {
                                    let items: Vec<_> = hits
                                        .iter()
                                        .filter(|t| content::group_of(t.key) == *g)
                                        .collect();
                                    if items.is_empty() {
                                        continue;
                                    }
                                    let has_current = items.iter().any(|t| t.key == current);
                                    egui::CollapsingHeader::new(RichText::new(*g).strong())
                                        .id_salt(("acd_guide_group", *g))
                                        .default_open(has_current || *g == "Getting started")
                                        .open(if has_current && state.scroll_to_top {
                                            Some(true)
                                        } else {
                                            None
                                        })
                                        .show(ui, |ui| {
                                            for t in items {
                                                if ui
                                                    .selectable_label(t.key == current, t.title)
                                                    .on_hover_text(t.summary)
                                                    .clicked()
                                                {
                                                    goto = Some(t.key.to_string());
                                                }
                                            }
                                        });
                                }
                            }
                        });
                },
            );
            ui.separator();
            ui.allocate_ui_with_layout(
                egui::vec2(detail_w, h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    let mut sa = egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_height(h)
                        .id_salt("acd_guide_detail");
                    if state.scroll_to_top {
                        sa = sa.vertical_scroll_offset(0.0);
                    }
                    sa.show(ui, |ui| match topic(&current) {
                        Some(t) => {
                            if let Some(k) = detail_ui(ui, t) {
                                goto = Some(k);
                            }
                        }
                        None => {
                            ui.weak("Unknown topic.");
                        }
                    });
                },
            );
        })
    });
    state.scroll_to_top = false;

    if back {
        if let Some(prev) = state.history.pop() {
            state.topic = Some(prev);
            state.scroll_to_top = true;
        }
    }
    if let Some(k) = goto {
        open(state, &k);
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(
        RichText::new(title)
            .strong()
            .color(ui.visuals().strong_text_color()),
    );
}

/// Render a topic; returns a key if the user clicked a related topic.
fn detail_ui(ui: &mut egui::Ui, t: &Topic) -> Option<String> {
    let mut goto = None;
    ui.heading(t.title);
    ui.label(RichText::new(t.key).monospace().weak().small());
    ui.add_space(4.0);
    ui.label(RichText::new(t.summary).italics());

    if !t.equation.is_empty() {
        section(ui, "Equation");
        egui::Frame::group(ui.style())
            .fill(ui.visuals().extreme_bg_color)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(t.equation).monospace()).wrap());
            });
        if ui.small_button("Copy equation").clicked() {
            ui.ctx().copy_text(t.equation.to_string());
        }
    }
    if !t.symbols.is_empty() {
        section(
            ui,
            if t.key == "glossary" {
                "Terms"
            } else {
                "Symbols"
            },
        );
        egui::Grid::new(("acd_guide_symbols", t.key))
            .num_columns(2)
            .spacing([12.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                for (sym, meaning) in t.symbols {
                    ui.label(RichText::new(*sym).monospace());
                    ui.add(egui::Label::new(*meaning).wrap());
                    ui.end_row();
                }
            });
    }
    for (title, text) in [
        ("Typical range", t.typical),
        ("Effect on the design", t.effect),
        ("Pitfalls", t.pitfalls),
    ] {
        if !text.is_empty() {
            section(ui, title);
            ui.add(egui::Label::new(text).wrap());
        }
    }
    if !t.source.is_empty() {
        section(ui, "Source");
        ui.add(egui::Label::new(RichText::new(t.source).color(Color32::GRAY)).wrap());
    }
    if !t.related.is_empty() {
        section(ui, "Related");
        ui.horizontal_wrapped(|ui| {
            for r in t.related {
                if let Some(rt) = topic(r) {
                    if ui.link(rt.title).on_hover_text(rt.summary).clicked() {
                        goto = Some(r.to_string());
                    }
                }
            }
        });
    }
    if !t.doc.is_empty() {
        section(ui, "Docs");
        let url = format!("{REPO_DOCS}{}", t.doc);
        if ui
            .link(format!("{} on GitHub", t.doc))
            .on_hover_text(&url)
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }
    goto
}

/// The first-run tour, as a panel above the status bar. Call after the status panel and before the
/// side and central panels so the content area shrinks to make room.
pub fn show_tour(ctx: &egui::Context, state: &mut State) {
    let Some(step) = state.tour else {
        // Keep the fade-out finishing quietly.
        ctx.animate_bool_with_time(egui::Id::new("acd_tour_fade"), false, FADE);
        return;
    };
    let t = ctx.animate_bool_with_time(egui::Id::new("acd_tour_fade"), true, FADE);
    let n = tour::STEPS.len();
    let s = &tour::STEPS[step.min(n - 1)];
    let mut next = None;
    let mut close = false;
    let mut learn: Option<&str> = None;
    let compact = crate::touch::compact(ctx);
    let text = if compact {
        s.compact_text.unwrap_or(s.text)
    } else {
        s.text
    };
    let p = crate::theme::pal(ctx);
    let frame = egui::Frame::NONE
        .fill(p.panel)
        .stroke(egui::Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::symmetric(16, 10));
    // A bottom panel (not a floating window) so the page shrinks above it instead of being covered.
    egui::TopBottomPanel::bottom("acd_tour_panel")
        .frame(frame)
        .resizable(false)
        .show_separator_line(false)
        .show(ctx, |ui| {
            ui.set_opacity(t);
            ui.set_max_width(760.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(s.title).heading());
            });
            ui.label(
                RichText::new(format!("Step {} of {n}", step + 1))
                    .weak()
                    .small(),
            );
            ui.add_space(4.0);
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.small_button("Learn more").clicked() {
                    learn = Some(s.topic);
                }
            });
            ui.separator();
            // On a narrow window (320 px slide-over) the checkbox gets its own row so the buttons keep room.
            let narrow = ui.available_width() < 340.0;
            if narrow {
                ui.checkbox(&mut state.tour_dont_show, "Don't show again");
            }
            ui.horizontal(|ui| {
                if !narrow {
                    ui.checkbox(&mut state.tour_dont_show, "Don't show again");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let last = step + 1 >= n;
                    if ui.button(if last { "Done" } else { "Next" }).clicked() {
                        if last {
                            state.tour_dont_show = true;
                            close = true;
                        } else {
                            next = Some(step + 1);
                        }
                    }
                    if ui
                        .add_enabled(step > 0, egui::Button::new("Back"))
                        .clicked()
                    {
                        next = Some(step - 1);
                    }
                    if ui.button("Skip").clicked() {
                        // A first-run tour is shown once: skipping it counts. The Guide reopens it.
                        state.tour_dont_show = true;
                        close = true;
                    }
                });
            });
        });
    if let Some(k) = learn {
        open(state, k);
    }
    if close {
        state.tour = None;
        if state.tour_dont_show {
            tour::dismiss();
        }
    } else if let Some(n) = next {
        state.tour = Some(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_topic_is_complete() {
        for t in TOPICS {
            assert!(!t.key.is_empty() && !t.title.is_empty(), "{}", t.key);
            assert!(!t.summary.is_empty(), "{} summary", t.key);
            assert!(
                !(t.effect.is_empty() && t.equation.is_empty() && t.symbols.is_empty()),
                "{} detail",
                t.key
            );
            assert!(
                t.summary.ends_with('.'),
                "{} summary should be a sentence",
                t.key
            );
            assert!(
                t.key
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.'),
                "{}",
                t.key
            );
        }
    }

    #[test]
    fn keys_unique_and_related_resolve() {
        let mut seen = HashSet::new();
        for t in TOPICS {
            assert!(seen.insert(t.key), "duplicate key {}", t.key);
        }
        for t in TOPICS {
            for r in t.related {
                assert!(topic(r).is_some(), "{} relates to unknown {}", t.key, r);
                assert_ne!(*r, t.key);
            }
        }
    }

    #[test]
    fn every_topic_has_a_group_and_docs_exist() {
        for t in TOPICS {
            let g = content::group_of(t.key);
            assert!(content::GROUPS.contains(&g));
            assert!(
                content::AREAS
                    .iter()
                    .any(|(_, p)| *p == t.key.split('.').next().unwrap()),
                "{} has no area",
                t.key
            );
            if !t.doc.is_empty() {
                let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../docs")
                    .join(t.doc);
                assert!(p.exists(), "{}", t.doc);
            }
        }
    }

    #[test]
    fn required_keys_present() {
        let need = [
            "constraint.cruise",
            "constraint.turn",
            "constraint.climb",
            "constraint.specific_excess_power",
            "constraint.takeoff_roll",
            "constraint.landing_roll",
            "constraint.stall",
            "constraint.beta",
            "constraint.cdr",
            "aero.cd0",
            "aero.k1",
            "aero.k2",
            "aero.cl_max_clean",
            "aero.cl_max_takeoff",
            "aero.cl_max_landing",
            "aero.delta_cd0_takeoff",
            "propulsion.high_bypass",
            "propulsion.low_bypass_dry",
            "propulsion.low_bypass_max",
            "propulsion.turbojet",
            "propulsion.propeller",
            "propulsion.throttle_ratio",
            "propulsion.engine",
            "propulsion.eta",
            "mass.payload",
            "mass.fixed_fraction",
            "mass.wing_mass_per_area",
            "mass.engine_specific",
            "mass.reserve",
            "mission.cruise",
            "mission.loiter",
            "mission.fixed",
            "method.mattingly",
            "method.torenbeek",
            "method.loftin",
            "layout.conventional",
            "layout.canard",
            "layout.tandem_wing",
            "layout.joined_wing",
            "layout.box_wing",
            "layout.flying_wing",
            "layout.blended_wing_body",
            "layout.twin_boom",
            "lift.none",
            "lift.stol",
            "lift.lift_plus_cruise",
            "lift.tiltrotor",
            "lift.vectored_thrust",
            "weights.simple",
            "weights.raymer",
            "weights.roskam",
            "pareto.trade_study",
            "trades.overview",
            "trades.tornado",
            "trades.carpet",
            "trades.drivers",
            "mdo.openmdao",
            "tools.analysis",
            "tools.verified",
            "report.export",
            "units.system",
            "surface.reading",
            "diagram.reading",
            "diagram.explain",
            "buildup.reading",
            "buildup.components",
            "glossary",
        ];
        for k in need {
            assert!(topic(k).is_some(), "missing {k}");
        }
        assert!(TOPICS.iter().any(|t| t.key.starts_with("overview.kpi.")));
        assert!(TOPICS.iter().any(|t| t.key.starts_with("objective.")));
    }

    #[test]
    fn search_finds_expected() {
        assert_eq!(
            search("stall").first().map(|t| t.key),
            Some("constraint.stall")
        );
        assert!(search("breguet").iter().any(|t| t.key == "mission.cruise"));
        assert!(search("lagrange")
            .iter()
            .any(|t| t.key == "mdo.multipliers"));
        assert!(search("Throttle RATIO")
            .iter()
            .any(|t| t.key == "propulsion.throttle_ratio"));
        assert!(search("zzzz-nothing").is_empty());
        assert_eq!(search("").len(), TOPICS.len());
        assert!(search("TR").iter().any(|t| t.key == "glossary"));
    }

    #[test]
    fn config_dir_override_and_tour_steps() {
        assert!((5..=8).contains(&tour::STEPS.len()));
        for s in tour::STEPS {
            assert!(topic(s.topic).is_some(), "{}", s.topic);
        }
    }

    #[test]
    fn tip_unknown_topic_is_noop() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let before = ui.min_rect();
                tip(ui, "does.not.exist");
                assert_eq!(before, ui.min_rect());
            });
        });
    }
    /// The Guide window must not creep: its size after the first frames stays put at fractional DPI.
    #[test]
    fn guide_window_size_is_stable_at_fractional_dpi() {
        for ppp in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
            let ctx = egui::Context::default();
            let mut st = State {
                open: true,
                topic: Some("constraint.takeoff_roll".into()),
                search: String::new(),
                history: Vec::new(),
                tour: None,
                tour_dont_show: false,
                scroll_to_top: true,
            };
            let mut heights = Vec::new();
            for _ in 0..80 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1360.0, 800.0),
                    )),
                    ..Default::default()
                };
                ctx.set_pixels_per_point(ppp);
                let _ = ctx.run(input, |ctx| show_guide(ctx, &mut st));
                if let Some(r) = ctx.memory(|m| m.area_rect(egui::Id::new("acd_guide_window"))) {
                    heights.push(r.height());
                }
            }
            let last = heights[heights.len() - 1];
            let settled = heights[40];
            assert!(
                (last - settled).abs() < 0.5,
                "Guide window grew from {settled} to {last} at {ppp}x"
            );
        }
    }
}

#[cfg(test)]
mod error_topics {
    #[test]
    fn every_error_link_has_a_topic() {
        for k in [
            "errors.load",
            "errors.save",
            "errors.engine",
            "errors.tool",
            "errors.infeasible",
        ] {
            assert!(super::topic(k).is_some(), "{k}");
        }
        for t in [
            crate::Tab::Diagram,
            crate::Tab::Optimizer,
            crate::Tab::Overview,
        ] {
            assert!(super::topic(super::topic_for_tab(t)).is_some());
        }
    }
}
