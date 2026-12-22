//! Links into the user guide: the copy installed with the app when there is one, so Help works
//! with no network, and otherwise a link that says it goes online.

use eframe::egui;
use std::path::{Path, PathBuf};

const ONLINE: &str = "https://bennygodwinm.github.io/AVIDES/";

/// The folder of the installed guide (it holds `index.html`): `help/` beside the program on
/// Windows, `Resources/help` in the macOS app, or `docs/_build/html` in a source checkout.
pub fn local_dir() -> Option<PathBuf> {
    let env = std::env::var_os("ACD_HELP_DIR").map(PathBuf::from);
    let exe = std::env::current_exe().ok();
    let dir = exe.as_deref().and_then(Path::parent);
    let near = dir.into_iter().flat_map(|d| {
        [
            Some(d.join("help")),
            d.parent().map(|p| p.join("Resources").join("help")),
            d.parent()
                .and_then(Path::parent)
                .map(|p| p.join("docs").join("_build").join("html")),
        ]
    });
    env.into_iter()
        .chain(near.flatten())
        .find(|d| d.join("index.html").is_file())
}

/// The built page of a guide source file: `workflow/x.md` is `workflow/x.html`.
pub fn page_of(doc: &str) -> String {
    match doc.strip_suffix(".md") {
        Some(stem) => format!("{stem}.html"),
        None => doc.to_string(),
    }
}

/// A `file:` address for a path, with spaces and the like escaped.
fn file_url(path: &Path) -> String {
    let p = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !p.starts_with('/') {
        out.push('/');
    }
    for b in p.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Where a guide page (for example `reference/ui.html`) opens from, and whether that is online.
fn target(dir: Option<&Path>, page: &str) -> (String, bool) {
    if let Some(d) = dir {
        let file = d.join(page);
        if file.is_file() {
            return (file_url(&file), false);
        }
    }
    (format!("{ONLINE}{page}"), true)
}

/// A link to a guide page. Without an installed copy the label says it opens online.
pub fn link(ui: &mut egui::Ui, label: &str, page: &str) -> egui::Response {
    let (url, online) = target(local_dir().as_deref(), page);
    let text = if online {
        format!("{label} (online)")
    } else {
        label.to_string()
    };
    let r = ui.link(text).on_hover_text(&url);
    if r.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_pages_open_from_disk_and_missing_ones_say_online() {
        let d = std::env::temp_dir().join(format!("acd help {}", std::process::id()));
        std::fs::create_dir_all(d.join("reference")).unwrap();
        std::fs::write(d.join("reference/ui.html"), "x").unwrap();
        let (url, online) = target(Some(&d), "reference/ui.html");
        assert!(!online && url.starts_with("file:///"), "{url}");
        assert!(
            url.contains("acd%20help") && url.ends_with("/reference/ui.html"),
            "{url}"
        );
        assert!(target(Some(&d), "nope.html").1);
        assert!(target(None, "reference/ui.html").1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn every_help_topic_points_at_a_guide_page_that_exists() {
        let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        for t in crate::help::content::TOPICS
            .iter()
            .filter(|t| !t.doc.is_empty())
        {
            assert!(docs.join(t.doc).is_file(), "{}: {}", t.key, t.doc);
        }
    }
}
