//! Background update check against GitHub Releases, with a one-click install.
//!
//! Runs once at start-up (skipped when `ACD_NO_UPDATE_CHECK` is set or in the self-test) and
//! shows a chip in the top bar: "Update vX.Y.Z" -> "Installing..." -> "Restart to finish".
//! Files are replaced in place by `acd-update` (checksum verified); the new version runs after
//! a restart.

use acd_update::ReleaseInfo;
use eframe::egui::{self, Color32, CornerRadius, RichText};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default)]
enum Phase {
    #[default]
    Idle,
    Available(Box<ReleaseInfo>),
    Installing(String),
    Ready(String),
    Failed(String),
}

#[derive(Default)]
pub struct State {
    phase: Arc<Mutex<Phase>>,
}

impl State {
    /// Remove leftovers of a previous update and start the check on a background thread.
    pub fn start(ctx: &egui::Context, enabled: bool) -> State {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                acd_update::cleanup_old(dir);
            }
        }
        let s = State::default();
        if enabled && std::env::var_os("ACD_NO_UPDATE_CHECK").is_none() {
            let phase = s.phase.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                if let Ok(Some(rel)) =
                    acd_update::check(acd_update::DEFAULT_REPO, env!("CARGO_PKG_VERSION"))
                {
                    *phase.lock().unwrap() = Phase::Available(Box::new(rel));
                    ctx.request_repaint();
                }
                // Network errors are silent: an offline machine must not nag.
            });
        }
        s
    }

    /// Draw the chip (nothing when there is no update).
    pub fn show(&self, ui: &mut egui::Ui, accent: Color32) {
        let phase = self.phase.lock().unwrap().clone();
        match phase {
            Phase::Idle => {}
            Phase::Available(rel) => {
                let b = egui::Button::new(
                    RichText::new(format!("⬇ Update to {}", rel.tag)).color(Color32::WHITE),
                )
                .fill(accent)
                .corner_radius(CornerRadius::same(14))
                .min_size(egui::vec2(0.0, 26.0));
                let tip = format!(
                    "Download and install {} ({}). Changes apply after a restart.",
                    rel.tag, rel.html_url
                );
                if ui.add(b).on_hover_text(tip).clicked() {
                    self.install(*rel, ui.ctx().clone());
                }
            }
            Phase::Installing(tag) => {
                ui.add(egui::Spinner::new());
                ui.label(format!("Installing {tag}…"));
            }
            Phase::Ready(tag) => {
                let b = egui::Button::new(
                    RichText::new(format!("↻ Restart into {tag}")).color(Color32::WHITE),
                )
                .fill(accent)
                .corner_radius(CornerRadius::same(14))
                .min_size(egui::vec2(0.0, 26.0));
                if ui
                    .add(b)
                    .on_hover_text("Close and reopen the app to finish the update")
                    .clicked()
                {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe).spawn();
                    }
                    std::process::exit(0);
                }
            }
            Phase::Failed(msg) => {
                ui.label(RichText::new("Update failed").color(Color32::from_rgb(220, 90, 80)))
                    .on_hover_text(msg);
            }
        }
    }

    fn install(&self, rel: ReleaseInfo, ctx: egui::Context) {
        *self.phase.lock().unwrap() = Phase::Installing(rel.tag.clone());
        let phase = self.phase.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<(), acd_update::UpdateError> {
                let exe = std::env::current_exe()
                    .map_err(|e| acd_update::UpdateError::Io("locating the app".into(), e))?;
                let dir = exe
                    .parent()
                    .unwrap_or(std::path::Path::new("."))
                    .to_path_buf();
                let tmp = std::env::temp_dir().join(format!("acd-update-{}", std::process::id()));
                let zip = acd_update::download_verified(&rel, &tmp)?;
                acd_update::apply_zip(&zip, &dir)?;
                let _ = std::fs::remove_dir_all(&tmp);
                Ok(())
            })();
            *phase.lock().unwrap() = match result {
                Ok(()) => Phase::Ready(rel.tag),
                Err(e) => Phase::Failed(e.to_string()),
            };
            ctx.request_repaint();
        });
    }
}
