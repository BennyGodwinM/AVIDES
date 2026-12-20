//! The unsaved-changes guard: closing the window, opening another project or starting a new one
//! asks first when the open project has edits that are not saved.

use crate::{controls, start, App};
use eframe::egui;
use std::path::PathBuf;

/// What the user asked for while the project had unsaved edits.
pub enum Pending {
    /// Close the window (desktop).
    Close,
    /// Open this project file.
    Load(PathBuf),
    /// A start-screen choice that replaces the project.
    Start(Box<start::Action>),
    /// Reload the bundled example.
    ResetExample,
}

impl Pending {
    fn describe(&self) -> &'static str {
        match self {
            Pending::Close => "closing the window",
            Pending::Load(_) => "opening another project",
            Pending::Start(_) | Pending::ResetExample => "starting another project",
        }
    }
}

impl App {
    /// Intercept a window-close request while there are unsaved edits (desktop), then draw the dialog.
    pub(crate) fn guard_ui(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        if ctx.input(|i| i.viewport().close_requested())
            && self.guard.is_none()
            && self.needs_confirm()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.guard = Some(Pending::Close);
        }
        let Some(pending) = &self.guard else {
            return;
        };
        let what = pending.describe();
        let name = if self.project.name.is_empty() {
            "This project".to_string()
        } else {
            format!("\u{201c}{}\u{201d}", self.project.name)
        };
        enum Choice {
            Save,
            Discard,
            Cancel,
        }
        let mut choice = None;
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!(
                    "{name} has changes that are not saved. Save them before {what}?"
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if controls::button(ui, "Save", controls::Kind::Primary).clicked() {
                        choice = Some(Choice::Save);
                    }
                    if controls::button(ui, "Discard changes", controls::Kind::Danger).clicked() {
                        choice = Some(Choice::Discard);
                    }
                    if controls::button(ui, "Cancel", controls::Kind::Secondary).clicked() {
                        choice = Some(Choice::Cancel);
                    }
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(Choice::Cancel);
        }
        match choice {
            None => {}
            Some(Choice::Cancel) => self.guard = None,
            Some(Choice::Discard) => self.proceed(ctx),
            Some(Choice::Save) => {
                self.save_dialog(false);
                // A cancelled save dialog leaves the edits unsaved: keep asking.
                if !self.unsaved() {
                    self.proceed(ctx);
                }
            }
        }
    }

    /// Carry out the action that was waiting for the answer.
    fn proceed(&mut self, ctx: &egui::Context) {
        let Some(p) = self.guard.take() else {
            return;
        };
        self.skip_guard = true;
        match p {
            Pending::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Pending::Load(path) => self.load_now(path),
            Pending::Start(a) => {
                let now = ctx.input(|i| i.time);
                self.start_action(ctx, *a, now);
            }
            Pending::ResetExample => self.set_project(
                acd_core::Project::from_toml(crate::EXAMPLE).unwrap(),
                "Example project loaded.".into(),
            ),
        }
        self.skip_guard = false;
    }
}
