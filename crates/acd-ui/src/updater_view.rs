//! The "what changed" list shared by the desktop update dialog and the browser reload prompt.
use crate::notes::Notes;
use crate::{controls, theme};
use eframe::egui;
use std::collections::HashSet;

/// Bullets shown per section before "Show all".
const SHOWN: usize = 4;

pub fn render_notes(ui: &mut egui::Ui, n: &Notes, expanded: &mut HashSet<String>) {
    let p = theme::pal(ui.ctx());
    if !n.headline.is_empty() {
        ui.label(egui::RichText::new(&n.headline).size(14.0));
        ui.add_space(6.0);
    }
    if n.sections.is_empty() {
        return;
    }
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for s in &n.sections {
                let col = match s.title.as_str() {
                    "Added" => p.good,
                    "Changed" => p.accent,
                    "Fixed" => p.warn,
                    _ => p.dim,
                };
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&s.title).strong().color(col));
                    controls::badge(ui, &s.items.len().to_string(), col);
                });
                let all = expanded.contains(&s.title);
                let shown = if all {
                    s.items.len()
                } else {
                    SHOWN.min(s.items.len())
                };
                for c in &s.items[..shown] {
                    ui.horizontal_top(|ui| {
                        ui.label(egui::RichText::new("•").color(col));
                        let r = ui.add(egui::Label::new(&c.summary).wrap());
                        if c.full.chars().count() > c.summary.chars().count() + 1 {
                            r.on_hover_text(&c.full);
                        }
                    });
                }
                if s.items.len() > SHOWN {
                    let t = if all {
                        "Show fewer".to_string()
                    } else {
                        format!("Show all {}", s.items.len())
                    };
                    if ui.link(t).clicked() {
                        if all {
                            expanded.remove(&s.title);
                        } else {
                            expanded.insert(s.title.clone());
                        }
                    }
                }
                ui.add_space(6.0);
            }
        });
}
