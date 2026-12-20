//! Small building blocks shared by the report-only study tabs (Performance, Energy): the empty
//! state with an "Load example values" button, the "Remove section" button, the "no report" notice, the
//! checks table and a key/value table.

use crate::{controls, theme, Ctx};
use acd_core::stability::{Check, Status};
use eframe::egui::{self, RichText};

/// Notes the solver wrote about a table that produced no report (it starts with `prefix`).
pub fn failure_notes<'a>(notes: &'a [String], prefix: &str) -> Vec<&'a str> {
    notes
        .iter()
        .filter(|n| n.starts_with(prefix))
        .map(String::as_str)
        .collect()
}

pub fn absent(ui: &mut egui::Ui, text: &str, button: &str, starter: &str) -> bool {
    ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
    ui.add_space(6.0);
    let clicked = controls::button(ui, button, controls::Kind::Primary).clicked();
    ui.add_space(2.0);
    ui.add(egui::Label::new(RichText::new(starter).small().weak()).wrap());
    clicked
}

pub fn remove_button<A>(ui: &mut egui::Ui, a: A, action: &mut Option<A>) {
    ui.add_space(4.0);
    if controls::button(ui, "Remove section", controls::Kind::Danger)
        .on_hover_text("Deletes this table from the open project (save to keep the change).")
        .clicked()
    {
        *action = Some(a);
    }
}

pub fn missing_report(ui: &mut egui::Ui, c: &Ctx, prefix: &str, what: &str) {
    let p = theme::pal(ui.ctx());
    let why = c
        .solution
        .map_or_else(Vec::new, |s| failure_notes(&s.notes, prefix));
    if why.is_empty() {
        ui.label(
            RichText::new(format!(
                "{what}: no report yet. Wait for the solve to finish."
            ))
            .color(p.dim),
        );
    }
    for w in why {
        ui.add(egui::Label::new(RichText::new(w).color(p.bad)).wrap());
    }
}

/// Limit text of a check: ">= lo", "<= hi", "lo to hi" or empty.
pub fn limit_text(lo: Option<f64>, hi: Option<f64>) -> String {
    match (lo, hi) {
        (Some(l), Some(h)) => format!("{l:.2} to {h:.2}"),
        (Some(l), None) => format!(">= {l:.2}"),
        (None, Some(h)) => format!("<= {h:.2}"),
        (None, None) => String::new(),
    }
}

/// Status, name, value and limit of each design check.
pub fn checks_list(ui: &mut egui::Ui, id: &str, checks: &[Check]) {
    let p = theme::pal(ui.ctx());
    if checks.is_empty() {
        ui.label(RichText::new("No checks.").weak());
        return;
    }
    egui::Grid::new(id)
        .num_columns(4)
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for ck in checks {
                let (mark, col) = match ck.status {
                    Status::Ok => ("ok", p.good),
                    Status::Warn => ("warn", p.warn),
                    Status::Fail => ("FAIL", p.bad),
                };
                controls::badge(ui, mark, col);
                ui.label(&ck.name).on_hover_text(&ck.note);
                ui.label(format!("{:.2}", ck.value));
                ui.label(RichText::new(limit_text(ck.lo, ck.hi)).weak());
                ui.end_row();
            }
        });
}

/// Two-column label and value table.
pub fn table(ui: &mut egui::Ui, id: &str, rows: &[(String, String)]) {
    // On a narrow window a long value would run past the edge of its card, so stack each row:
    // the label above, the value wrapping beneath it.
    if ui.available_width() < 900.0 {
        for (k, v) in rows {
            ui.label(RichText::new(k).weak().small());
            ui.add(egui::Label::new(v).wrap());
            ui.add_space(4.0);
        }
        return;
    }
    egui::Grid::new(id)
        .num_columns(2)
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for (k, v) in rows {
                ui.label(RichText::new(k).weak());
                ui.label(v);
                ui.end_row();
            }
        });
}
