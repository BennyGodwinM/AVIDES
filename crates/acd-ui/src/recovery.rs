//! Crash recovery and the saved/unsaved indicator.
//!
//! While there are unsaved edits the app keeps a recovery copy next to the project file
//! (`<name>.avides.autosave`), never over the file itself. On the next launch or open it offers to
//! bring that copy back, with the time and a list of what differs. In the browser the copy lives in
//! localStorage.

use crate::{controls, sig, App};
use eframe::egui;
use std::path::PathBuf;

/// How often the recovery copy is refreshed while there are unsaved edits, in seconds.
const WRITE_EVERY: f64 = 20.0;

/// A recovery copy found for the open project.
pub struct Offer {
    text: String,
    /// Unix seconds when the copy was written.
    when: u64,
    /// "label: old to new" lines, at most `SHOWN`.
    lines: Vec<String>,
    total: usize,
}

const SHOWN: usize = 8;

/// Where the recovery copy of a project is kept: beside the file, or in the config folder when the
/// project has no file yet.
#[cfg(not(target_arch = "wasm32"))]
pub fn sidecar(path_text: &str) -> Option<PathBuf> {
    if path_text.is_empty() {
        return crate::theme::config_sibling("recovery-untitled.avides.autosave");
    }
    let p = PathBuf::from(path_text);
    let name = p.file_name()?.to_string_lossy().into_owned();
    Some(p.with_file_name(format!("{name}.autosave")))
}

#[cfg(not(target_arch = "wasm32"))]
fn read(path_text: &str) -> Option<(String, u64)> {
    let p = sidecar(path_text)?;
    let text = std::fs::read_to_string(&p).ok()?;
    let when = std::fs::metadata(&p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Some((text, when))
}

#[cfg(target_arch = "wasm32")]
fn read(_path_text: &str) -> Option<(String, u64)> {
    let text = crate::plat::web::local_get("avides.recovery")?;
    let when = crate::plat::web::local_get("avides.recovery.t")?
        .parse()
        .ok()?;
    Some((text, when))
}

fn write(path_text: &str, text: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(p) = sidecar(path_text) {
        let _ = std::fs::write(p, text);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path_text;
        crate::plat::web::local_set("avides.recovery", text);
        crate::plat::web::local_set(
            "avides.recovery.t",
            &acd_versions::time::now_unix().to_string(),
        );
    }
}

/// Remove the recovery copy of this project.
pub fn clear(path_text: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(p) = sidecar(path_text) {
        let _ = std::fs::remove_file(p);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path_text;
        crate::plat::web::local_remove("avides.recovery");
        crate::plat::web::local_remove("avides.recovery.t");
    }
}

impl App {
    /// Refresh the saved/unsaved state (cheap, at most five times a second), write the recovery copy
    /// while there are unsaved edits, and keep the window title in step.
    pub(crate) fn recovery_tick(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if now - self.unsaved_at > 0.2 {
            self.unsaved_at = now;
            self.unsaved_now = self.unsaved();
        }
        self.sync_title(ctx);
        // A read-only policy: whatever slipped through to the project is taken back.
        if self.unsaved_now && self.policy.read_only {
            if let Some(base) = self.ro_base.clone() {
                self.project = base;
                self.needs_solve = true;
                self.mark_saved();
                self.say("Read-only by site policy: the edit was discarded.");
                return;
            }
        }
        if self.selftest.is_some() || self.shot.is_some() {
            return;
        }
        if self.unsaved_now {
            if now - self.recovery_at > WRITE_EVERY {
                self.recovery_at = now;
                if let Ok(t) = self.project_toml_with(false) {
                    write(&self.path_text, &t);
                    self.recovery_dirty = true;
                }
            }
        } else if self.recovery_dirty {
            clear(&self.path_text);
            self.recovery_dirty = false;
        }
    }

    /// "● name - AVIDES" while there are unsaved edits.
    fn sync_title(&mut self, ctx: &egui::Context) {
        let name = if self.project.name.is_empty() {
            "Untitled"
        } else {
            &self.project.name
        };
        let title = format!(
            "{}{name} - AVIDES",
            if self.unsaved_now { "\u{25cf} " } else { "" }
        );
        if title != self.title_set {
            #[cfg(not(target_arch = "wasm32"))]
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            #[cfg(target_arch = "wasm32")]
            {
                let _ = ctx;
                crate::plat::web::set_title(&title);
            }
            self.title_set = title;
        }
    }

    /// Look for a recovery copy of the open project newer than the file and offer it.
    pub(crate) fn check_recovery(&mut self) {
        if self.selftest.is_some() || self.shot.is_some() || self.recovery_offer.is_some() {
            return;
        }
        let Some((text, when)) = read(&self.path_text) else {
            return;
        };
        let Ok(copy) = acd_core::Project::from_toml(&text) else {
            clear(&self.path_text);
            return;
        };
        let sys = self.units;
        let d = acd_versions::diff::diff_trees(
            &acd_versions::diff::tree(&self.project_now()),
            &acd_versions::diff::tree(&copy),
        );
        if d.is_empty() {
            // Nothing to bring back: the copy matches the file.
            clear(&self.path_text);
            return;
        }
        let lines = d
            .changes
            .iter()
            .take(SHOWN)
            .map(|c| {
                format!(
                    "{}: {} \u{2192} {}",
                    c.label(),
                    c.old_text(sys),
                    c.new_text(sys)
                )
            })
            .collect();
        self.recovery_offer = Some(Offer {
            text,
            when,
            lines,
            total: d.changes.len(),
        });
    }

    /// The "Recover unsaved work" dialog.
    pub(crate) fn recovery_ui(&mut self, ctx: &egui::Context) {
        let Some(o) = &self.recovery_offer else {
            return;
        };
        enum Choice {
            Recover,
            Discard,
        }
        let mut choice = None;
        let name = if self.project.name.is_empty() {
            "this project".to_string()
        } else {
            format!("\u{201c}{}\u{201d}", self.project.name)
        };
        egui::Window::new("Recover unsaved work")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!(
                    "AVIDES kept a copy of edits to {name} that were never saved ({}). It differs from the saved file in {} place(s):",
                    acd_versions::time::format_utc(o.when),
                    o.total
                ));
                ui.add_space(4.0);
                for l in &o.lines {
                    ui.label(egui::RichText::new(l).small().monospace());
                }
                if o.total > o.lines.len() {
                    ui.weak(format!("and {} more", o.total - o.lines.len()));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if controls::button(ui, "Recover", controls::Kind::Primary).clicked() {
                        choice = Some(Choice::Recover);
                    }
                    if controls::button(ui, "Discard the copy", controls::Kind::Secondary).clicked() {
                        choice = Some(Choice::Discard);
                    }
                });
            });
        match choice {
            None => {}
            Some(Choice::Discard) => {
                clear(&self.path_text);
                self.recovery_offer = None;
            }
            Some(Choice::Recover) => {
                if let Some(o) = self.recovery_offer.take() {
                    if let Ok(p) = acd_core::Project::from_toml(&o.text) {
                        let base = sig::project_hash(&self.project_now());
                        self.set_project(p, "Recovered unsaved work.".into());
                        // The recovered edits are still unsaved: compare against the file as it was.
                        self.saved_hash = base;
                        self.recovery_dirty = true;
                    }
                }
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn sidecar_sits_beside_the_project_file() {
        let p = sidecar("/work/x/wing.avides").unwrap();
        assert_eq!(p, PathBuf::from("/work/x/wing.avides.autosave"));
    }

    #[test]
    fn write_read_clear_round_trip() {
        let dir = std::env::temp_dir().join(format!("avides-rec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.avides").display().to_string();
        write(&file, "name = \"x\"\n");
        let (text, when) = read(&file).unwrap();
        assert_eq!(text, "name = \"x\"\n");
        assert!(when > 0);
        clear(&file);
        assert!(read(&file).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
