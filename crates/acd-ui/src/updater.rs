//! Update prompt: checks GitHub Releases in the background and, when a newer version exists,
//! shows its release notes and the integrity status. Nothing is installed unless the user accepts.
use acd_update as up;
use eframe::egui;
use std::sync::mpsc::{channel, Receiver};

enum Msg {
    Found(Box<up::Release>),
    Progress(u64, u64),
    Ready(std::path::PathBuf, up::Kind),
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    rx: Option<Receiver<Msg>>,
    release: Option<up::Release>,
    progress: Option<(u64, u64)>,
    ready: Option<(std::path::PathBuf, up::Kind)>,
    error: Option<String>,
    dismissed: bool,
    settings: Option<up::Settings>,
}

impl Updater {
    /// Start the startup check unless the user opted out (or `skip`, e.g. in CI self-tests).
    pub fn start(skip: bool) -> Self {
        let settings = up::Settings::load();
        let mut u = Self {
            settings: Some(settings.clone()),
            ..Default::default()
        };
        if skip || !settings.check_on_startup || cfg!(not(any(windows, target_os = "macos"))) {
            u.dismissed = true;
            return u;
        }
        let (tx, rx) = channel();
        u.rx = Some(rx);
        std::thread::spawn(move || {
            if let Ok(Some(r)) = up::check(env!("CARGO_PKG_VERSION")) {
                if settings.skipped.as_deref() != Some(&r.tag_name) {
                    let _ = tx.send(Msg::Found(Box::new(r)));
                }
            }
        });
        u
    }

    fn accept(&mut self) {
        let Some(rel) = self.release.clone() else {
            return;
        };
        let kind = std::env::current_exe()
            .map(|e| up::install_kind(&e))
            .unwrap_or(up::Kind::Zip);
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.progress = Some((0, 0));
        std::thread::spawn(move || {
            let t2 = tx.clone();
            match up::download_verified(&rel, kind, &up::download_dir(), &mut |d, t| {
                let _ = t2.send(Msg::Progress(d, t));
            }) {
                Ok(p) => tx.send(Msg::Ready(p, kind)),
                Err(e) => tx.send(Msg::Failed(e.to_string())),
            }
            .ok();
        });
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Found(r) => self.release = Some(*r),
                    Msg::Progress(d, t) => self.progress = Some((d, t)),
                    Msg::Ready(p, k) => {
                        self.progress = None;
                        self.ready = Some((p, k));
                    }
                    Msg::Failed(e) => {
                        self.progress = None;
                        self.error = Some(e);
                    }
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let Some(rel) = self.release.clone() else {
            return;
        };
        if self.dismissed {
            return;
        }
        let mut open = true;
        egui::Window::new(format!("Update available: {}", rel.tag_name))
            .collapsible(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.label(format!(
                    "You are running {}. Release checks passed: the release was built and tested by CI, and the download is verified against its SHA-256 checksum before anything is installed.",
                    env!("CARGO_PKG_VERSION")
                ));
                ui.add_space(6.0);
                ui.strong("What changed");
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    ui.label(rel.notes());
                });
                ui.add_space(6.0);
                if let Some(e) = &self.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, e);
                }
                if let Some((d, t)) = self.progress {
                    let f = if t > 0 { d as f32 / t as f32 } else { 0.0 };
                    ui.add(egui::ProgressBar::new(f).text("Downloading and verifying..."));
                } else if let Some((p, k)) = self.ready.clone() {
                    ui.label("Verified. The app will close, install the update and restart.");
                    if ui.button("Install and restart").clicked() {
                        match up::apply(k, &p) {
                            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                            Err(e) => self.error = Some(e.to_string()),
                        }
                    }
                } else {
                    ui.horizontal(|ui| {
                        if ui.button("Update now").clicked() {
                            self.error = None;
                            self.accept();
                        }
                        if ui.button("Later").clicked() {
                            self.dismissed = true;
                        }
                        if ui.button("Skip this version").clicked() {
                            let mut s = self.settings.clone().unwrap_or_default();
                            s.skipped = Some(rel.tag_name.clone());
                            s.save();
                            self.dismissed = true;
                        }
                    });
                }
                ui.add_space(4.0);
                let mut on = self.settings.as_ref().map(|s| s.check_on_startup).unwrap_or(true);
                if ui.checkbox(&mut on, "Check for updates at startup").changed() {
                    let mut s = self.settings.clone().unwrap_or_default();
                    s.check_on_startup = on;
                    s.save();
                    self.settings = Some(s);
                }
            });
        if !open {
            self.dismissed = true;
        }
    }
}
