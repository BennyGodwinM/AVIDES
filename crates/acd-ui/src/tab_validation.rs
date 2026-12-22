//! Validation tab: the validation dossier (`acd-validation`), the same numbers `acd validate`
//! prints. It does not depend on the open project. The dossier is evaluated the first time the tab
//! is opened (on a background thread on the desktop).

use crate::{controls, theme};
use acd_validation::dossier::{CaseResult, ClassStats, Dossier, Verification};
use eframe::egui::{self, RichText};

#[derive(Default)]
pub struct State {
    dossier: Option<Result<Dossier, String>>,
    #[cfg(not(target_arch = "wasm32"))]
    pending: Option<std::sync::mpsc::Receiver<Result<Dossier, String>>>,
    /// Selected class; None shows every class.
    class: Option<String>,
    misses_only: bool,
}

impl State {
    #[cfg(not(target_arch = "wasm32"))]
    fn load(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.pending {
            if let Ok(d) = rx.try_recv() {
                self.dossier = Some(d);
                self.pending = None;
            }
        } else if self.dossier.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(acd_validation::dossier::run());
                ctx.request_repaint();
            });
            self.pending = Some(rx);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn load(&mut self, _ctx: &egui::Context) {
        if self.dossier.is_none() {
            self.dossier = Some(acd_validation::dossier::run());
        }
    }
}

/// The web address inside a source text, if it names one.
fn url_in(source: &str) -> Option<String> {
    source
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| "(),;".contains(c)))
        .find(|w| {
            let host = w.trim_start_matches("https://").split('/').next();
            w.contains('/') && host.is_some_and(|h| h.contains('.'))
        })
        .map(|w| {
            if w.starts_with("https://") {
                w.to_string()
            } else {
                format!("https://{w}")
            }
        })
}

fn number(x: f64) -> String {
    if x.abs() >= 100.0 {
        format!("{x:.0}")
    } else if x.abs() >= 10.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.4}")
    }
}

/// `text` cut to `n` characters with an ellipsis; hover shows the rest.
fn clipped(text: &str, n: usize) -> String {
    match text.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_string(),
    }
}

fn value(x: f64, unit: &str) -> String {
    if unit == "-" {
        number(x)
    } else {
        format!("{} {unit}", number(x))
    }
}

fn percent(x: Option<f64>, signed: bool) -> String {
    match x {
        Some(v) if signed => format!("{v:+.1}%"),
        Some(v) => format!("{v:.1}%"),
        None => "not validated".to_string(),
    }
}

pub fn show(st: &mut State, ui: &mut egui::Ui) {
    st.load(ui.ctx());
    let p = theme::pal(ui.ctx());
    let d = match &st.dossier {
        None => {
            let w = ui.available_width();
            theme::skeleton(ui, egui::vec2(w, 120.0));
            return;
        }
        Some(Err(e)) => {
            ui.colored_label(p.bad, format!("The dossier could not be evaluated: {e}"));
            return;
        }
        Some(Ok(d)) => d,
    };
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            theme::caption(
                ui,
                "Published values beside what AVIDES computes for them. These check the methods, not your project.",
                "guide.workflow",
            );
            theme::card(ui, "By class (verified values only)", |ui| {
                classes(ui, &d.classes, &mut st.class);
            });
            theme::card(ui, "Cases", |ui| {
                ui.horizontal(|ui| {
                    let picked = st.class.clone();
                    ui.label(picked.as_deref().unwrap_or("All classes"));
                    if picked.is_some() && controls::button(ui, "Show all classes", controls::Kind::Ghost).clicked() {
                        st.class = None;
                    }
                    ui.label("Misses only");
                    controls::switch(ui, &mut st.misses_only);
                });
                let shown: Vec<&CaseResult> = d
                    .cases
                    .iter()
                    .filter(|c| st.class.as_deref().is_none_or(|k| k == c.class))
                    .filter(|c| !st.misses_only || !c.pass)
                    .collect();
                cases(ui, &shown);
            });
            let ci_only: Vec<&str> = d
                .suites
                .iter()
                .filter(|s| !s.in_dossier)
                .map(|s| s.title.as_str())
                .collect();
            theme::card(ui, "Checked in automated tests only", |ui| {
                for t in ci_only {
                    ui.label(RichText::new(t).small());
                }
            });
        });
}

fn head(ui: &mut egui::Ui, names: &[&str]) {
    for n in names {
        ui.label(RichText::new(*n).small().weak());
    }
    ui.end_row();
}

fn classes(ui: &mut egui::Ui, stats: &[ClassStats], selected: &mut Option<String>) {
    egui::ScrollArea::horizontal()
        .id_salt("validation_classes_scroll")
        .show(ui, |ui| {
            egui::Grid::new("validation_classes")
                .striped(true)
                .num_columns(5)
                .show(ui, |ui| {
                    head(ui, &["Class", "Cases", "Mean |error|", "RMSPE", "Worst"]);
                    for k in stats {
                        let on = selected.as_deref() == Some(k.class.as_str());
                        if ui.selectable_label(on, &k.class).clicked() {
                            *selected = (!on).then(|| k.class.clone());
                        }
                        ui.label(k.verified.to_string());
                        ui.label(percent(k.mean_abs_error_percent, false));
                        ui.label(percent(k.rmspe_percent, false));
                        let worst = ui.label(percent(k.worst_error_percent, true));
                        if let Some(id) = &k.worst_case {
                            worst.on_hover_text(id);
                        }
                        ui.end_row();
                    }
                });
        });
}

fn cases(ui: &mut egui::Ui, shown: &[&CaseResult]) {
    let p = theme::pal(ui.ctx());
    egui::ScrollArea::horizontal()
        .id_salt("validation_cases_scroll")
        .show(ui, |ui| {
            egui::Grid::new("validation_cases")
                .striped(true)
                .num_columns(7)
                .show(ui, |ui| {
                    head(
                        ui,
                        &[
                            "Result",
                            "Case",
                            "Published",
                            "AVIDES",
                            "Error",
                            "Tolerance",
                            "Source",
                        ],
                    );
                    for c in shown {
                        let (text, color) = match (c.pass, c.known_miss) {
                            (true, false) => ("pass", p.good),
                            (false, true) => ("known miss", p.warn),
                            _ => ("unexpected", p.bad),
                        };
                        controls::badge(ui, text, color);
                        ui.label(clipped(&c.title, 56))
                            .on_hover_text(format!("{}\n{}: {}", c.title, c.id, c.quantity));
                        ui.label(value(c.published, &c.unit));
                        ui.label(value(c.computed, &c.unit));
                        ui.label(format!("{:+.1}%", c.error_percent));
                        ui.label(format!("{:.1}%", c.tolerance_percent))
                            .on_hover_text(&c.tolerance_origin);
                        let verified = match c.status {
                            Verification::Verified => "",
                            Verification::Unverified => " (unverified)",
                        };
                        let full = format!("{}, {}{verified}", c.source, c.locator);
                        let label = clipped(&full, 40);
                        match url_in(&c.source) {
                            Some(url) => ui.hyperlink_to(label, url).on_hover_text(full),
                            None => ui.label(label).on_hover_text(full),
                        };
                        ui.end_row();
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_is_taken_from_the_source_text() {
        assert_eq!(
            url_in("Page cessna.txtav.com/en/piston/x and product card (fetched 2026-12-17)")
                .as_deref(),
            Some("https://cessna.txtav.com/en/piston/x")
        );
        assert_eq!(url_in("Roskam, Airplane Design Part I, Ch. 2"), None);
        assert_eq!(url_in("Textron prints 124 ktas; W/S 14.7 lb/ft2"), None);
    }

    /// The tab lays out with the dossier loaded, at a desktop and a phone width.
    #[test]
    fn tab_draws_the_dossier() {
        for width in [1280.0, 390.0] {
            let ctx = egui::Context::default();
            let mut st = State {
                dossier: Some(acd_validation::dossier::run()),
                ..Default::default()
            };
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Default::default(),
                    egui::vec2(width, 800.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show(&mut st, ui));
            });
            assert!(!out.shapes.is_empty());
        }
    }
}
