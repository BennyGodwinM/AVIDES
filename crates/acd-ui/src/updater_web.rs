//! Browser build: no self-update (the page is always the latest deployed version).
pub struct Updater;

impl Updater {
    pub fn start(_skip: bool) -> Self {
        Updater
    }
    pub fn show(&mut self, _ctx: &eframe::egui::Context) {}
}
