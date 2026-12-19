//! Checklist shown in place of the results while a new project still lacks its required inputs.

use crate::controls::{self, Kind};
use crate::theme;
use acd_core::draft::Draft;
use acd_core::Project;
use eframe::egui::{self, RichText};

/// True when the project's draft still needs inputs before it can be sized.
pub fn pending(p: &Project) -> bool {
    p.draft.as_ref().is_some_and(Draft::pending)
}

/// Draw the checklist. Returns true when the user asks to open the Editor.
pub fn show(ui: &mut egui::Ui, p: &Project) -> bool {
    let Some(d) = &p.draft else { return false };
    let mut go = false;
    theme::card(ui, "Set these to size your aircraft", |ui| {
        ui.label(
            RichText::new(format!(
                "A new project starts empty of your numbers. The {} class supplies typical starting values for everything else; they are marked \"default\" and listed in the report. Results appear once the inputs below are set.",
                d.class_label()
            ))
            .small()
            .weak(),
        );
        ui.add_space(6.0);
        for r in &d.required {
            ui.horizontal(|ui| {
                ui.label(RichText::new("[ ]").monospace());
                ui.label(RichText::new(Draft::label(r)).strong());
            });
        }
        ui.add_space(8.0);
        if controls::button(ui, "Open the Editor", Kind::Primary).clicked() {
            go = true;
        }
    });
    go
}
