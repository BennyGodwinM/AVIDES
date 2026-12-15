//! Browser build: no sync (the HTTP client needs sockets and the browser has no folder to sync).
//! The page still opens so a person finds it, and says why it does nothing.
use eframe::egui::{self, RichText};

#[derive(Default)]
pub struct State {
    pub open: bool,
}

impl State {
    pub fn auto_run(&mut self, _ctx: &egui::Context, _what: &str) {
        self.open = true;
    }
}

pub fn show(ctx: &egui::Context, st: &mut State) {
    if !st.open {
        return;
    }
    let mut open = true;
    egui::Window::new("Sync")
        .open(&mut open)
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 56.0])
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(RichText::new("Sync is not available in the browser").strong());
            ui.label("Nothing is uploaded. Use the desktop app to sync projects, presets and settings with a server.");
        });
    if !open {
        st.open = false;
    }
}
