//! The appearance has ONE owner: `theme::apply`, called only from `App::commit_appearance` (the
//! user's own choice: theme button, palette, Settings) and once at startup. Nothing else may touch
//! egui's theme, visuals or global style, and nothing may follow the system appearance at runtime
//! (iPadOS flips it by itself at dusk, which used to change the app's theme on a menu click or a
//! drag). This test reads the sources and fails if any other code path can do it.
use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Calls that change egui's global look. `ui.style_mut()` and `ui.visuals_mut()` are scoped to one
/// widget and are fine; the context-level ones below are not.
const FORBIDDEN: &[&str] = &[
    "set_visuals",
    "set_theme",
    "set_style",
    "set_zoom_factor",
    "all_styles_mut",
    "options_mut",
    "ThemePreference",
    "follow_system",
    ".style_mut(|", // ctx.style_mut(|s| ...) is the global form; ui.style_mut() has no closure
];

#[test]
fn only_theme_rs_changes_the_look() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    sources(&root, &mut files);
    let mut bad = vec![];
    for f in files {
        if f.file_name().is_some_and(|n| n == "theme.rs") {
            continue;
        }
        let text = fs::read_to_string(&f).unwrap();
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for pat in FORBIDDEN {
                if code.contains(pat) {
                    bad.push(format!("{}:{}: `{}`", f.display(), i + 1, pat));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "only theme.rs may change egui's theme, visuals or style:\n{}",
        bad.join("\n")
    );
}

#[test]
fn appearance_is_applied_only_by_its_owner() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    sources(&root, &mut files);
    let mut sites = vec![];
    for f in files {
        let text = fs::read_to_string(&f).unwrap();
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        if name == "theme.rs" {
            continue;
        }
        for (i, line) in text.lines().enumerate() {
            if line.contains("theme::apply(") {
                sites.push(format!("{name}:{}", i + 1));
            }
        }
    }
    // Startup, the touch-mode switch (needs the larger style), and commit_appearance.
    assert!(
        sites.len() <= 3,
        "theme::apply may be called only at startup, on the switch to touch mode and from commit_appearance; found {sites:?}"
    );
}

#[test]
fn system_appearance_is_read_only_at_startup() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    sources(&root, &mut files);
    let mut reads = vec![];
    for f in files {
        let text = fs::read_to_string(&f).unwrap();
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("system_theme()") {
                reads.push(format!("{name}:{}", i + 1));
            }
        }
    }
    assert!(
        reads.len() <= 1 && reads.iter().all(|r| r.starts_with("lib.rs")),
        "the system appearance may be read once, at startup, never per frame: {reads:?}"
    );
}
