//! "Edit history" card at the top of the Versions tab: every recorded change with who, when,
//! what and why; the reason can be written or edited, and any entry can be rolled back to.

use crate::theme;
use acd_core::history::HistoryEntry;
use acd_versions::time;
use eframe::egui::{self, RichText, Ui};

#[derive(Default)]
pub struct State {
    confirm: Option<usize>,
    hidden: bool,
}

/// Roll the project back to just before this entry (index into the log).
pub struct Revert(pub usize);

pub fn show(ui: &mut Ui, st: &mut State, log: &mut [HistoryEntry]) -> Option<Revert> {
    let mut out = None;
    let now = time::now_unix();
    let p = theme::pal(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(RichText::new("EDIT HISTORY").small().color(p.dim));
        ui.label(
            RichText::new(format!(
                "{} recorded {}, saved in the project file",
                log.len(),
                if log.len() == 1 { "change" } else { "changes" }
            ))
            .small()
            .weak(),
        );
        let label = if st.hidden { "Show" } else { "Hide" };
        if ui.small_button(label).clicked() {
            st.hidden = !st.hidden;
        }
    });
    if st.hidden {
        return None;
    }
    if log.is_empty() {
        ui.label("Nothing yet. Every edit you make from now on is listed here with the time, your name and the old and new values.");
        return None;
    }
    egui::ScrollArea::vertical()
        .id_salt("edit-history")
        .max_height(240.0)
        .show(ui, |ui| {
            for i in (0..log.len()).rev() {
                let e = &mut log[i];
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("{} · {}", time::ago(now, e.t), time::format_utc(e.t)))
                            .small()
                            .color(p.dim),
                    );
                    ui.label(RichText::new(&e.by).small().strong());
                    ui.label(&e.summary);
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Why").small().weak());
                    ui.add(
                        egui::TextEdit::singleline(&mut e.why)
                            .hint_text("add a reason (optional)")
                            .desired_width(280.0),
                    );
                    if st.confirm == Some(i) {
                        if ui.button("Confirm: restore to before this edit").clicked() {
                            out = Some(Revert(i));
                            st.confirm = None;
                        }
                        if ui.button("Cancel").clicked() {
                            st.confirm = None;
                        }
                    } else if ui
                        .small_button("Restore to before this")
                        .on_hover_text("Puts the project back as it was before this edit. Later edits stay listed, and the restore is recorded as a new entry.")
                        .clicked()
                    {
                        st.confirm = Some(i);
                    }
                });
                if e.changes.len() > 1 || e.changes.first().is_some_and(|c| c.label.len() > 40) {
                    egui::CollapsingHeader::new(RichText::new(format!("{} changes", e.changes.len())).small())
                        .id_salt(("hist-changes", i))
                        .show(ui, |ui| {
                            for c in e.changes.iter().take(40) {
                                ui.label(RichText::new(format!("{}: {} to {}", c.label, c.old, c.new)).small());
                            }
                            if e.changes.len() > 40 {
                                ui.label(RichText::new(format!("and {} more", e.changes.len() - 40)).small().weak());
                            }
                        });
                }
                ui.separator();
            }
        });
    out
}
