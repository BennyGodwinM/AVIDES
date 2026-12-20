//! Command palette (Ctrl/Cmd+K): jump to any tab or run any app action by typing a few letters.

use crate::theme::{Density, Scheme};
use eframe::egui::{self, Align2, Key, RichText};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Goto(usize),
    Optimize,
    ToggleSidebar,
    ToggleInspector,
    DockInspector(bool),
    Guide,
    StartScreen,
    Accessibility,
    Settings,
    Diagnostics,
    Sync,
    AskClaude,
    Airfoil,
    Gallery,
    Scheme(Scheme),
    Density(Density),
    Units(bool),
    ResetExample,
}

#[derive(Default)]
pub struct State {
    query: String,
    sel: usize,
}

/// Subsequence match score (lower is better); `None` when the letters do not appear in order.
fn score(query: &str, text: &str) -> Option<usize> {
    let t = text.to_lowercase();
    let mut pos = 0;
    let mut first = None;
    for qc in query.to_lowercase().chars().filter(|c| !c.is_whitespace()) {
        let i = t[pos..].find(qc)? + pos;
        first.get_or_insert(i);
        pos = i + qc.len_utf8();
    }
    Some(first.unwrap_or(0) * 4 + (pos - first.unwrap_or(0)))
}

/// Show the palette; returns the chosen action. `tabs` are the tab labels in order.
pub fn show(ctx: &egui::Context, st: &mut Option<State>, tabs: &[&str]) -> Option<Action> {
    let s = st.as_mut()?;
    let mut entries: Vec<(String, &str, Action)> = Vec::new();
    for (i, t) in tabs.iter().enumerate() {
        entries.push((format!("Go to {t}"), "Navigate", Action::Goto(i)));
    }
    entries.push(("Run optimizer".into(), "Action", Action::Optimize));
    entries.push(("Show or hide sidebar".into(), "View", Action::ToggleSidebar));
    entries.push((
        "Show or hide inspector".into(),
        "View",
        Action::ToggleInspector,
    ));
    entries.push((
        "Dock inspector on the left".into(),
        "View",
        Action::DockInspector(true),
    ));
    entries.push((
        "Dock inspector on the right".into(),
        "View",
        Action::DockInspector(false),
    ));
    entries.push(("Open the guide".into(), "Help", Action::Guide));
    entries.push(("Show the start screen".into(), "Help", Action::StartScreen));
    entries.push(("Settings and preferences".into(), "Setup", Action::Settings));
    entries.push((
        "Frame diagnostics (timing)".into(),
        "Setup",
        Action::Diagnostics,
    ));
    entries.push((
        "Accessibility settings".into(),
        "View",
        Action::Accessibility,
    ));
    entries.push((
        "Airfoil design (constrained section design)".into(),
        "Tool",
        Action::Airfoil,
    ));
    entries.push(("Sync settings (cloud sync)".into(), "Setup", Action::Sync));
    entries.push((
        "Ask Claude (assistant, uses your own API key)".into(),
        "Help",
        Action::AskClaude,
    ));
    entries.push(("Component gallery".into(), "View", Action::Gallery));
    for sc in Scheme::ALL {
        entries.push((
            format!("Colour scheme: {}", sc.label()),
            "View",
            Action::Scheme(sc),
        ));
    }
    entries.push((
        "Density: comfortable".into(),
        "View",
        Action::Density(Density::Comfortable),
    ));
    entries.push((
        "Density: compact".into(),
        "View",
        Action::Density(Density::Compact),
    ));
    entries.push(("Units: SI".into(), "Setup", Action::Units(true)));
    entries.push(("Units: Imperial".into(), "Setup", Action::Units(false)));
    entries.push((
        "Reload the example project".into(),
        "Project",
        Action::ResetExample,
    ));

    let mut hits: Vec<(usize, &(String, &str, Action))> = entries
        .iter()
        .filter_map(|e| score(&s.query, &e.0).map(|sc| (sc, e)))
        .collect();
    hits.sort_by_key(|(sc, _)| *sc);
    let n = hits.len();
    let (down, up, enter, esc) = ctx.input(|i| {
        (
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::Enter),
            i.key_pressed(Key::Escape),
        )
    });
    if down && n > 0 {
        s.sel = (s.sel + 1) % n;
    }
    if up && n > 0 {
        s.sel = (s.sel + n - 1) % n;
    }
    s.sel = s.sel.min(n.saturating_sub(1));
    let mut chosen = None;
    let p = crate::theme::pal(ctx);
    egui::Window::new("palette")
        .title_bar(false)
        .anchor(Align2::CENTER_TOP, [0.0, 80.0])
        .fixed_size([520.0, 0.0])
        .resizable(false)
        .show(ctx, |ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut s.query)
                    .hint_text("Type a command or tab name…")
                    .desired_width(f32::INFINITY)
                    .frame(false),
            );
            r.request_focus();
            if r.changed() {
                s.sel = 0;
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .min_scrolled_height(280.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, (_, (label, group, action))) in hits.iter().enumerate() {
                        let on = i == s.sel;
                        let resp = ui.horizontal(|ui| {
                            ui.set_min_width(ui.available_width());
                            let t = RichText::new(label).color(if on { p.text } else { p.dim });
                            let l = ui.selectable_label(on, t);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(RichText::new(*group).small().color(p.dim));
                                },
                            );
                            l
                        });
                        if on {
                            resp.response.scroll_to_me(None);
                        }
                        if resp.inner.clicked() {
                            chosen = Some(*action);
                        }
                    }
                    if n == 0 {
                        ui.label(RichText::new("No matches").color(p.dim));
                    }
                });
        });
    if enter && n > 0 {
        chosen = Some(hits[s.sel].1 .2);
    }
    if esc || chosen.is_some() {
        *st = None;
    }
    chosen
}

pub fn open() -> Option<State> {
    Some(State::default())
}

/// Open with a preset query (screenshots and tests).
pub fn open_with(q: &str) -> Option<State> {
    Some(State {
        query: q.into(),
        sel: 0,
    })
}
