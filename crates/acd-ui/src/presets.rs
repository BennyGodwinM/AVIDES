//! Presets: built-in class presets, bundled example projects and per-user presets stored as TOML
//! files in `<config>/acd/presets` (`%APPDATA%` on Windows, `$XDG_CONFIG_HOME` or `~/.config`
//! elsewhere).

use acd_core::library::{self, AircraftClass};
use acd_core::Project;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A saved preset: metadata plus a full project.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Aircraft class id it derives from (e.g. `fighter`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    pub project: Project,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Class,
    Example,
}

/// A built-in entry. The project is parsed only when needed.
#[derive(Clone, Debug)]
pub struct BuiltIn {
    #[allow(dead_code)]
    pub id: String,
    pub name: String,
    pub group: Group,
    pub class: Option<AircraftClass>,
    text: Option<&'static str>,
}

const EXAMPLES: &[(&str, &str, &str)] = &[
    (
        "fighter",
        "Lightweight fighter",
        include_str!("../../../examples/fighter.toml"),
    ),
    (
        "c172",
        "Cessna 172S-class piston single",
        include_str!("../../../examples/c172.toml"),
    ),
    (
        "f16",
        "F-16A-class fighter",
        include_str!("../../../examples/f16.toml"),
    ),
    (
        "bixler",
        "Bixler 2 class electric glider",
        include_str!("../../../examples/bixler.toml"),
    ),
    (
        "turboprop_trainer",
        "Turboprop trainer",
        include_str!("../../../examples/turboprop_trainer.toml"),
    ),
    (
        "layout_blended_wing_body",
        "Layout: blended wing body",
        include_str!("../../../examples/layout_blended_wing_body.toml"),
    ),
    (
        "layout_canard",
        "Layout: canard",
        include_str!("../../../examples/layout_canard.toml"),
    ),
    (
        "layout_flying_wing",
        "Layout: flying wing",
        include_str!("../../../examples/layout_flying_wing.toml"),
    ),
    (
        "layout_stol",
        "Layout: STOL",
        include_str!("../../../examples/layout_stol.toml"),
    ),
    (
        "layout_tandem",
        "Layout: tandem wing",
        include_str!("../../../examples/layout_tandem.toml"),
    ),
    (
        "layout_twin_boom",
        "Layout: twin boom",
        include_str!("../../../examples/layout_twin_boom.toml"),
    ),
    (
        "layout_vstol_vectored",
        "Layout: V/STOL vectored thrust",
        include_str!("../../../examples/layout_vstol_vectored.toml"),
    ),
    (
        "layout_vtol_lift_plus_cruise",
        "Layout: VTOL lift + cruise",
        include_str!("../../../examples/layout_vtol_lift_plus_cruise.toml"),
    ),
    (
        "layout_vtol_tiltrotor",
        "Layout: VTOL tiltrotor",
        include_str!("../../../examples/layout_vtol_tiltrotor.toml"),
    ),
    (
        "component_weights_gaa",
        "Component weights: Raymer GA",
        include_str!("../../../examples/component_weights_gaa.toml"),
    ),
    (
        "weights_raymer",
        "Weights: Raymer statistical",
        include_str!("../../../examples/weights_raymer.toml"),
    ),
    (
        "weights_roskam",
        "Weights: Roskam Class I",
        include_str!("../../../examples/weights_roskam.toml"),
    ),
];

/// All built-in presets (cheap: nothing is parsed).
pub fn builtins() -> Vec<BuiltIn> {
    let mut v: Vec<BuiltIn> = library::classes()
        .iter()
        .map(|&c| BuiltIn {
            id: format!("class:{}", c.id()),
            name: c.label().to_string(),
            group: Group::Class,
            class: Some(c),
            text: None,
        })
        .collect();
    v.extend(EXAMPLES.iter().map(|(id, name, text)| BuiltIn {
        id: format!("example:{id}"),
        name: name.to_string(),
        group: Group::Example,
        class: None,
        text: Some(text),
    }));
    v
}

/// Leading `#` comment lines of an example file, joined: its description.
pub fn leading_comment(text: &str) -> String {
    text.lines()
        .take_while(|l| l.starts_with('#'))
        .map(|l| l.trim_start_matches('#').trim())
        .collect::<Vec<_>>()
        .join(" ")
}

impl BuiltIn {
    /// Parse the project and describe it.
    pub fn load(&self) -> Result<Preset, String> {
        match (self.class, self.text) {
            (Some(c), _) => {
                let t = library::template(c);
                Ok(Preset {
                    name: self.name.clone(),
                    description: t.summary.to_string(),
                    class: Some(c.id().to_string()),
                    project: t.project,
                })
            }
            (None, Some(text)) => {
                let project = Project::from_toml(text).map_err(|e| e.to_string())?;
                Ok(Preset {
                    name: self.name.clone(),
                    description: leading_comment(text),
                    class: None,
                    project,
                })
            }
            _ => Err("empty preset".into()),
        }
    }
}

/// Per-user preset folder, if a home/config location can be determined.
pub fn user_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("acd").join("presets"))
}

/// File-name-safe form of a preset name.
pub fn slug(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if s.is_empty() {
        "preset".into()
    } else {
        s
    }
}

#[derive(Clone, Debug)]
pub struct UserPreset {
    pub path: PathBuf,
    pub preset: Preset,
}

/// Read all `*.toml` presets in `dir`, sorted by name. Unreadable files are reported, not fatal.
pub fn list(dir: &Path) -> (Vec<UserPreset>, Vec<String>) {
    let mut ok = Vec::new();
    let mut bad = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (ok, bad);
    };
    for e in rd.flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) != Some("toml") {
            continue;
        }
        match read(&path) {
            Ok(preset) => ok.push(UserPreset { path, preset }),
            Err(e) => bad.push(format!("{}: {e}", path.display())),
        }
    }
    ok.sort_by_key(|p| p.preset.name.to_lowercase());
    (ok, bad)
}

pub fn read(path: &Path) -> Result<Preset, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let p: Preset = toml::from_str(&text).map_err(|e| e.to_string())?;
    p.project.validate().map_err(|e| e.to_string())?;
    Ok(p)
}

fn write(path: &Path, p: &Preset) -> Result<(), String> {
    let text = toml::to_string_pretty(p).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// Save to `dir/<slug>.toml`; a different preset already using that file name gets a `-2`, `-3` suffix.
/// `replace` is the file the preset came from (overwritten in place).
pub fn save(dir: &Path, p: &Preset, replace: Option<&Path>) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if let Some(r) = replace {
        write(r, p)?;
        return Ok(r.to_path_buf());
    }
    let base = slug(&p.name);
    let mut path = dir.join(format!("{base}.toml"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base}-{n}.toml"));
        n += 1;
    }
    write(&path, p)?;
    Ok(path)
}

pub fn delete(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

/// Rename a preset (the file moves to the new slug when free).
pub fn rename(dir: &Path, path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let mut p = read(path)?;
    p.name = new_name.trim().to_string();
    if p.name.is_empty() {
        return Err("name must not be empty".into());
    }
    let new = save(dir, &p, None)?;
    if new != path {
        delete(path)?;
    }
    Ok(new)
}

pub fn export_project(path: &Path, p: &Project) -> Result<(), String> {
    let text = toml::to_string_pretty(p).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

pub fn import_project(path: &Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    // Accept either a plain project file or a preset file.
    match Project::from_toml(&text) {
        Ok(p) => Ok(p),
        Err(e) => match toml::from_str::<Preset>(&text) {
            Ok(p) => p
                .project
                .validate()
                .map(|_| p.project)
                .map_err(|e| e.to_string()),
            Err(_) => Err(e.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("acd-presets-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn every_builtin_loads_and_validates() {
        for b in builtins() {
            let p = b.load().unwrap_or_else(|e| panic!("{}: {e}", b.id));
            p.project.validate().unwrap();
        }
    }

    #[test]
    fn save_load_rename_delete_round_trip() {
        let dir = tmp("rt");
        let b = &builtins()[0];
        let mut p = b.load().unwrap();
        p.name = "My Fighter #1".into();
        p.description = "tinkered".into();
        p.project.aero.cd0 = 0.0234;
        p.project.constraints[0].enabled = false;
        let path = save(&dir, &p, None).unwrap();
        assert_eq!(path.file_name().unwrap(), "my-fighter-1.toml");
        // Same name again does not overwrite.
        let path2 = save(&dir, &p, None).unwrap();
        assert_ne!(path, path2);
        let (list_, bad) = list(&dir);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(list_.len(), 2);
        let q = &list_.iter().find(|u| u.path == path).unwrap().preset;
        assert_eq!(q.name, "My Fighter #1");
        assert_eq!(q.description, "tinkered");
        assert_eq!(q.class, p.class);
        assert_eq!(q.project.aero.cd0, 0.0234);
        assert!(!q.project.constraints[0].enabled);
        assert_eq!(q.project.constraints.len(), p.project.constraints.len());
        // Rename moves the file.
        let moved = rename(&dir, &path, "Renamed").unwrap();
        assert!(moved.ends_with("renamed.toml") && !path.exists());
        assert_eq!(read(&moved).unwrap().name, "Renamed");
        delete(&moved).unwrap();
        delete(&path2).unwrap();
        assert!(list(&dir).0.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_export_and_bad_files() {
        let dir = tmp("io");
        std::fs::create_dir_all(&dir).unwrap();
        let p = builtins()[0].load().unwrap().project;
        let f = dir.join("p.toml");
        export_project(&f, &p).unwrap();
        assert_eq!(import_project(&f).unwrap().name, p.name);
        std::fs::write(dir.join("junk.toml"), "not = [valid").unwrap();
        let (ok, bad) = list(&dir);
        assert_eq!(ok.len(), 0);
        assert_eq!(bad.len(), 2); // plain project is not a preset file; junk is junk
        assert!(import_project(&dir.join("junk.toml")).is_err());
        assert!(import_project(&dir.join("missing.toml")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_dir_uses_config_locations() {
        if let Some(d) = user_dir() {
            assert!(d.ends_with("acd/presets") || d.ends_with("acd\\presets"));
        }
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("  Hello, World! "), "hello-world");
        assert_eq!(slug("???"), "preset");
    }
}
