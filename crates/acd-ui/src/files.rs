//! Project files on touch devices. rfd has no iOS backend, so projects live in the app's
//! Documents folder (visible in the Files app because `UIFileSharingEnabled` is set) and are
//! managed by an in-app browser: list `.toml`, open, new, duplicate, rename, delete.
//! Files are the same project TOML the desktop app reads and writes.
//!
//! The file operations are plain functions over a directory so they can be tested on any host.
use crate::theme;
use eframe::egui::{self, vec2, RichText};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The folder projects and reports live in, when the in-app browser is used (iOS, or
/// `ACD_UI_TOUCH=1`). `ACD_UI_DOCS` overrides it (used for screenshots on Linux).
pub fn docs_dir() -> Option<PathBuf> {
    if !crate::touch::forced() {
        return None;
    }
    let dir = std::env::var_os("ACD_UI_DOCS")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Documents")))?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub bytes: u64,
}

/// `.toml` files directly inside `dir`, sorted by name (case-insensitive).
pub fn list(dir: &Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let md = e.metadata().ok()?;
            if !(md.is_file() && path.extension().is_some_and(|x| x == "toml")) {
                return None;
            }
            Some(Entry {
                name: path.file_stem()?.to_string_lossy().into_owned(),
                path,
                modified: md.modified().ok(),
                bytes: md.len(),
            })
        })
        .collect();
    v.sort_by_key(|e| e.name.to_lowercase());
    v
}

/// A safe file stem from user input: no path separators or dots at the start, trimmed.
pub fn clean_name(raw: &str) -> Option<String> {
    let s: String = raw
        .trim()
        .trim_end_matches(".toml")
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '-'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_start_matches('.').trim().to_string();
    (!s.is_empty() && s.len() <= 120).then_some(s)
}

/// `dir/stem.toml`, or `dir/stem 2.toml`, `stem 3.toml`... when taken.
pub fn unique_path(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.toml"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{stem} {n}.toml")))
        .find(|p| !p.exists())
        .expect("unbounded range")
}

pub fn duplicate(path: &Path) -> Result<PathBuf, String> {
    let dir = path.parent().ok_or("no folder")?;
    let stem = path.file_stem().ok_or("no name")?.to_string_lossy();
    let to = unique_path(dir, &format!("{stem} copy"));
    std::fs::copy(path, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

pub fn rename(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let stem = clean_name(new_name).ok_or("Enter a file name")?;
    let dir = path.parent().ok_or("no folder")?;
    let to = dir.join(format!("{stem}.toml"));
    if to == path {
        return Ok(to);
    }
    if to.exists() {
        return Err(format!("\"{stem}\" already exists"));
    }
    std::fs::rename(path, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

pub fn delete(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

/// Write `text` as a new project (never overwrites): returns the path.
pub fn create(dir: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    let stem = clean_name(name).ok_or("Enter a file name")?;
    let p = unique_path(dir, &stem);
    std::fs::write(&p, text).map_err(|e| e.to_string())?;
    Ok(p)
}

/// Put one example in an empty folder so the Files app and the browser are not blank on first launch.
pub fn seed(dir: &Path, example: &str) {
    if list(dir).is_empty() {
        let _ = std::fs::write(dir.join("Example fighter.toml"), example);
    }
}

fn age(t: Option<SystemTime>) -> String {
    let Some(secs) = t.and_then(|t| t.elapsed().ok()).map(|d| d.as_secs()) else {
        return String::new();
    };
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86399 => format!("{} h ago", secs / 3600),
        _ => format!("{} d ago", secs / 86400),
    }
}

/// What the user asked for in the browser this frame.
pub enum Action {
    Open(PathBuf),
    /// Create a new project from the bundled example under this name.
    New(String),
    /// Save the open project under this name (new file).
    SaveCurrent(String),
    Close,
}

pub struct Browser {
    pub open: bool,
    dir: PathBuf,
    entries: Vec<Entry>,
    name: String,
    renaming: Option<(PathBuf, String)>,
    confirm_delete: Option<PathBuf>,
    pub message: String,
    dirty: bool,
}

impl Browser {
    pub fn new(dir: PathBuf) -> Self {
        Browser {
            open: false,
            entries: Vec::new(),
            dir,
            name: String::new(),
            renaming: None,
            confirm_delete: None,
            message: String::new(),
            dirty: true,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn refresh(&mut self) {
        self.dirty = true;
    }

    /// The window. `current` is the path of the open project, shown highlighted.
    pub fn show(&mut self, ctx: &egui::Context, current: Option<&Path>) -> Option<Action> {
        if !self.open {
            return None;
        }
        if self.dirty {
            self.entries = list(&self.dir);
            self.dirty = false;
        }
        let p = theme::pal(ctx);
        let screen = ctx.content_rect();
        let w = (screen.width() - 24.0).clamp(280.0, 640.0);
        let h = (screen.height() - 90.0).clamp(300.0, 720.0);
        let mut action = None;
        let mut open = true;
        egui::Window::new("Projects")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(vec2(w, h))
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{}\nIn the Files app this is On My iPad > Aircraft Designer. Reports are written to its Reports folder.",
                        self.dir.display()
                    ))
                    .small()
                    .color(p.dim),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.name)
                            .hint_text("new file name")
                            .desired_width(ui.available_width() - 190.0),
                    );
                    let ok = clean_name(&self.name).is_some();
                    if ui.add_enabled(ok, egui::Button::new("New")).on_hover_text("New project from the bundled example").clicked() {
                        action = Some(Action::New(self.name.clone()));
                    }
                    if ui.add_enabled(ok, egui::Button::new("Save here")).on_hover_text("Save the open project as a new file").clicked() {
                        action = Some(Action::SaveCurrent(self.name.clone()));
                    }
                });
                if !self.message.is_empty() {
                    ui.label(RichText::new(&self.message).color(p.warn));
                }
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.entries.is_empty() {
                        ui.weak("No .toml projects here yet.");
                    }
                    let entries = self.entries.clone();
                    for e in entries {
                        let is_cur = current == Some(e.path.as_path());
                        let rename_here = self.renaming.as_ref().is_some_and(|r| r.0 == e.path);
                        let del_here = self.confirm_delete.as_deref() == Some(e.path.as_path());
                        theme::card_frame(ctx).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if rename_here {
                                let mut commit = false;
                                let mut cancel = false;
                                if let Some((_, buf)) = &mut self.renaming {
                                    ui.horizontal(|ui| {
                                        let r = ui.add(egui::TextEdit::singleline(buf).desired_width(ui.available_width() - 190.0));
                                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                            commit = true;
                                        }
                                        commit |= ui.button("Rename").clicked();
                                        cancel = ui.button("Cancel").clicked();
                                    });
                                }
                                if commit {
                                    let to = self.renaming.take().map(|r| r.1).unwrap_or_default();
                                    match rename(&e.path, &to) {
                                        Ok(_) => self.message.clear(),
                                        Err(m) => self.message = m,
                                    }
                                    self.dirty = true;
                                } else if cancel {
                                    self.renaming = None;
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    let title = RichText::new(&e.name).strong();
                                    let title = if is_cur { title.color(p.accent) } else { title };
                                    ui.add(egui::Label::new(title).truncate());
                                });
                                ui.label(
                                    RichText::new(format!("{} · {:.1} kB{}", age(e.modified), e.bytes as f64 / 1024.0, if is_cur { " · open" } else { "" }))
                                        .small()
                                        .color(p.dim),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button("Open").clicked() {
                                        action = Some(Action::Open(e.path.clone()));
                                    }
                                    if ui.button("Duplicate").clicked() {
                                        match duplicate(&e.path) {
                                            Ok(_) => self.message.clear(),
                                            Err(m) => self.message = m,
                                        }
                                        self.dirty = true;
                                    }
                                    if ui.button("Rename").clicked() {
                                        self.renaming = Some((e.path.clone(), e.name.clone()));
                                    }
                                    if del_here {
                                        if ui.button(RichText::new("Confirm delete").color(p.bad)).clicked() {
                                            match delete(&e.path) {
                                                Ok(()) => self.message.clear(),
                                                Err(m) => self.message = m,
                                            }
                                            self.confirm_delete = None;
                                            self.dirty = true;
                                        }
                                        if ui.button("Keep").clicked() {
                                            self.confirm_delete = None;
                                        }
                                    } else if ui.button("Delete").clicked() {
                                        self.confirm_delete = Some(e.path.clone());
                                    }
                                });
                            }
                        });
                    }
                });
            });
        if !open {
            self.open = false;
            action = Some(Action::Close);
        }
        if matches!(action, Some(Action::New(_) | Action::SaveCurrent(_))) {
            self.name.clear();
            self.dirty = true;
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("acd-files-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  a/b.toml ").as_deref(), Some("a-b"));
        assert_eq!(clean_name("..hidden").as_deref(), Some("hidden"));
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name(".toml"), None);
    }

    #[test]
    fn create_list_duplicate_rename_delete() {
        let d = tmp("ops");
        let a = create(&d, "Alpha", "x = 1").unwrap();
        let b = create(&d, "Alpha", "x = 2").unwrap();
        assert_eq!(b.file_name().unwrap(), "Alpha 2.toml");
        std::fs::write(d.join("notes.txt"), "ignored").unwrap();
        assert_eq!(
            list(&d).iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Alpha", "Alpha 2"]
        );
        let c = duplicate(&a).unwrap();
        assert_eq!(c.file_name().unwrap(), "Alpha copy.toml");
        assert_eq!(std::fs::read_to_string(&c).unwrap(), "x = 1");
        let c2 = duplicate(&a).unwrap();
        assert_eq!(c2.file_name().unwrap(), "Alpha copy 2.toml");
        let r = rename(&c, "Bravo").unwrap();
        assert!(r.exists() && !c.exists());
        assert!(rename(&r, "Alpha 2").is_err());
        delete(&r).unwrap();
        assert!(!r.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn seed_only_fills_an_empty_folder() {
        let d = tmp("seed");
        seed(&d, "a = 1");
        assert_eq!(list(&d).len(), 1);
        seed(&d, "a = 2");
        assert_eq!(list(&d).len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
