//! Compare tab: every option of one configuration choice (arrangement, wing position, tail, engine
//! mount, lift system), each sized on the project's own requirements, with its cited pros and cons.
//! The data and the sizing live in `acd_core::configurations`; this file only draws them.

use crate::controls::{self, Kind};
use crate::theme;
use acd_core::configurations::{self, Choice, Comparison, ConfigOption, Point};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, RichText};

/// The choices that can be compared, as (knowledge-base group, label).
const GROUPS: [(&str, &str); 5] = [
    ("arrangement", "Arrangement"),
    ("wing_position", "Wing position"),
    ("tail", "Tail"),
    ("engine_mount", "Engine mount"),
    ("lift_system", "Lift system"),
];

#[derive(Default)]
pub struct State {
    group: usize,
    /// Option whose full pros and cons are open.
    open: Option<&'static str>,
    /// Scroll to those points once, so a click on a name visibly does something.
    reveal: bool,
    /// The comparison of the group shown, and what it was computed from.
    cache: Option<(u64, usize, Result<Comparison, String>)>,
}

/// The project with the picked option applied.
pub struct Apply {
    pub project: Box<Project>,
    pub label: String,
    /// What the change did besides the choice itself (factors or drawn geometry set aside).
    pub notes: Vec<String>,
}

fn choice_of(group: &str, id: &str) -> Choice {
    let mut c = Choice::default();
    let slot = match group {
        "arrangement" => &mut c.arrangement,
        "wing_position" => &mut c.wing_position,
        "tail" => &mut c.tail,
        "engine_mount" => &mut c.engine_mount,
        _ => &mut c.lift_system,
    };
    *slot = Some(id.to_string());
    c
}

/// The id the project currently has in `group`, when it names one.
fn current(p: &Project, group: &str) -> Option<String> {
    let name = |v: serde_json::Result<serde_json::Value>| v.ok()?.as_str().map(str::to_string);
    match group {
        "arrangement" => name(serde_json::to_value(p.layout.kind)),
        "lift_system" => name(serde_json::to_value(p.layout.lift_system)),
        _ => p
            .oml
            .as_ref()
            .and_then(|o| o.get(group))
            .and_then(|v| v.as_str())
            .map(str::to_string),
    }
}

/// How far a row's numbers can be relied on, from the notes of its sizing.
fn trust(notes: &[String]) -> Option<(&'static str, &str)> {
    let find = |word: &str| notes.iter().find(|n| n.contains(word));
    if let Some(n) = find("airliner") {
        Some(("check", n))
    } else {
        find("placeholder").map(|n| ("estimate", n.as_str()))
    }
}

pub fn show(
    state: &mut State,
    ui: &mut egui::Ui,
    project: &Project,
    u: UnitSystem,
) -> Option<Apply> {
    let p = theme::pal(ui.ctx());
    let mut apply = None;
    ui.heading("Which configuration?");
    theme::caption(
        ui,
        "Every option is sized against this project's requirements and mission. Weights are compared with the design as it is now.",
        "compare.overview",
    );
    ui.add_space(6.0);
    let labels: Vec<&str> = GROUPS.iter().map(|g| g.1).collect();
    ui.horizontal_wrapped(|ui| {
        if controls::segmented(ui, &mut state.group, &labels) {
            state.open = None;
        }
    });
    ui.add_space(8.0);
    let group = GROUPS[state.group.min(GROUPS.len() - 1)].0;
    let kb = configurations::knowledge();
    let options: Vec<&'static ConfigOption> = kb.group(group).collect();
    let key = crate::sig::project_hash(project);
    if !matches!(&state.cache, Some((k, g, _)) if *k == key && *g == state.group) {
        let choices: Vec<Choice> = options.iter().map(|o| choice_of(group, &o.id)).collect();
        state.cache = Some((key, state.group, configurations::compare(project, &choices)));
    }
    let Some((_, _, result)) = &state.cache else {
        return None;
    };
    let cmp = match result {
        Ok(c) => c,
        Err(e) => {
            ui.colored_label(p.warn, format!("The options could not be sized: {e}"));
            return None;
        }
    };
    let now = current(project, group);
    let base = cmp.baseline.metrics;
    let weight_changes = cmp.cases.iter().any(|c| {
        c.metrics
            .zip(base)
            .is_none_or(|(m, b)| (m.takeoff_mass - b.takeoff_mass).abs() >= 0.5)
    });
    if !weight_changes {
        ui.label(
            RichText::new(
                "None of these changes the sized weight, so weigh them on their pros and cons.",
            )
            .strong(),
        );
        ui.add_space(4.0);
    }
    egui::ScrollArea::both()
        .id_salt("compare-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let full = ui.available_width().max(880.0);
            let side = (full - 150.0 - 130.0 - 90.0 - 90.0 - 60.0) / 2.0;
            let widths = [150.0, 130.0, 90.0, side, side, 90.0];
            egui::Grid::new("compare-table")
                .striped(true)
                .spacing([10.0, 10.0])
                .show(ui, |ui| {
                    for (h, w) in [
                        "Option",
                        "Takeoff weight",
                        "Wing area",
                        "For",
                        "Against",
                        "",
                    ]
                    .iter()
                    .zip(widths)
                    {
                        cell(ui, w, |ui| {
                            ui.label(RichText::new(*h).small().weak());
                        });
                    }
                    ui.end_row();
                    for (o, case) in options.iter().zip(&cmp.cases) {
                        let chosen = now.as_deref() == Some(o.id.as_str());
                        cell(ui, widths[0], |ui| {
                            let open = state.open == Some(o.id.as_str());
                            if ui
                                .selectable_label(open, RichText::new(&o.name).strong())
                                .on_hover_text("Show every point and its source")
                                .clicked()
                            {
                                state.open = (!open).then_some(o.id.as_str());
                                state.reveal = !open;
                            }
                            if chosen {
                                controls::badge(ui, "current", p.accent);
                            }
                            if let Some((tag, why)) = trust(&case.notes) {
                                ui.scope(|ui| controls::badge(ui, tag, p.warn))
                                    .response
                                    .on_hover_text(why);
                            }
                        });
                        cell(ui, widths[1], |ui| match case.metrics {
                            Some(m) => {
                                ui.label(u.fmt(Dim::Mass, m.takeoff_mass));
                                if let Some(b) = base {
                                    let d = m.takeoff_mass - b.takeoff_mass;
                                    let (text, color) = if d.abs() < 0.5 {
                                        ("same".to_string(), p.dim)
                                    } else if d > 0.0 {
                                        (format!("+{}", u.fmt(Dim::Mass, d)), p.bad)
                                    } else {
                                        (format!("-{}", u.fmt(Dim::Mass, -d)), p.good)
                                    };
                                    ui.label(RichText::new(text).small().color(color));
                                }
                            }
                            None => {
                                ui.colored_label(p.warn, "not feasible");
                            }
                        });
                        cell(ui, widths[2], |ui| {
                            if let Some(m) = case.metrics {
                                ui.label(u.fmt(Dim::Area, m.wing_area));
                            }
                        });
                        cell(ui, widths[3], |ui| {
                            if let Some(x) = o.pros.first() {
                                ui.label(RichText::new(&x.text).color(p.good));
                            }
                        });
                        cell(ui, widths[4], |ui| {
                            if let Some(x) = o.cons.first() {
                                ui.label(RichText::new(&x.text).color(p.bad));
                            }
                        });
                        cell(ui, widths[5], |ui| {
                            let button = ui.add_enabled_ui(!chosen, |ui| {
                                controls::button(ui, "Use this", Kind::Secondary)
                            });
                            if button.inner.clicked() {
                                if let Ok((next, notes)) = case.choice.apply(project) {
                                    apply = Some(Apply {
                                        project: Box::new(next),
                                        label: case.label.clone(),
                                        notes,
                                    });
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
            let picked = options
                .iter()
                .zip(&cmp.cases)
                .find(|(o, _)| state.open == Some(o.id.as_str()));
            if let Some((o, case)) = picked {
                ui.add_space(12.0);
                let top = ui.cursor().min;
                detail(ui, o, &case.notes);
                if std::mem::take(&mut state.reveal) {
                    ui.scroll_to_rect(
                        egui::Rect::from_min_size(top, egui::vec2(1.0, 1.0)),
                        Some(egui::Align::TOP),
                    );
                }
            }
        });
    apply
}

fn cell(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        add(ui);
    });
}

fn detail(ui: &mut egui::Ui, o: &ConfigOption, notes: &[String]) {
    let kb = configurations::knowledge();
    let point = |ui: &mut egui::Ui, x: &Point| {
        let book = kb
            .books
            .get(&x.book)
            .map_or(x.book.as_str(), String::as_str);
        ui.label(format!("• {}", x.text));
        ui.label(
            RichText::new(format!("    {book}, {}", x.loc))
                .small()
                .weak(),
        );
    };
    theme::card(ui, &o.name, |ui| {
        ui.label(&o.summary);
        if let Some(x) = &o.choose_when {
            ui.add_space(6.0);
            ui.label(RichText::new("Choose when").strong());
            point(ui, x);
        }
        for (title, list) in [("For", &o.pros), ("Against", &o.cons)] {
            ui.add_space(6.0);
            ui.label(RichText::new(title).strong());
            for x in list {
                point(ui, x);
            }
        }
        if let Some(e) = configurations::effects(&o.group, &o.id) {
            for (title, list) in [
                ("What AVIDES changes for it", &e.modelled),
                ("What AVIDES does not model", &e.not_modelled),
            ] {
                ui.add_space(6.0);
                ui.label(RichText::new(title).strong());
                for line in list {
                    ui.label(format!("• {line}"));
                }
            }
        }
        for n in notes {
            ui.add_space(4.0);
            ui.label(RichText::new(n).small().weak());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_has_options_the_engine_accepts() {
        for (group, _) in GROUPS {
            let n = configurations::knowledge().group(group).count();
            assert!(n > 1, "{group}");
            for o in configurations::knowledge().group(group) {
                assert!(!choice_of(group, &o.id).options().is_empty(), "{}", o.id);
            }
        }
    }

    #[test]
    fn the_current_choice_is_read_back_after_applying_it() {
        let base = acd_core::library::instantiate(
            acd_core::library::AircraftClass::Light,
            &Default::default(),
        )
        .unwrap();
        for (group, _) in GROUPS {
            for o in configurations::knowledge().group(group) {
                let (next, _) = choice_of(group, &o.id).apply(&base).unwrap();
                assert_eq!(current(&next, group).as_deref(), Some(o.id.as_str()));
            }
        }
    }

    #[test]
    fn trust_tags_come_from_the_notes() {
        let notes = vec!["Some factors are placeholder values".to_string()];
        assert_eq!(trust(&notes).map(|t| t.0), Some("estimate"));
        let notes = vec![notes[0].clone(), "from an airliner table".to_string()];
        assert_eq!(trust(&notes).map(|t| t.0), Some("check"));
        assert!(trust(&[]).is_none());
    }
}
