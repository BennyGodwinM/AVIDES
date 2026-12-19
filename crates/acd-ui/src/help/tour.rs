//! First-run quick tour and its "don't show again" marker file.

use std::path::PathBuf;

pub struct Step {
    pub title: &'static str,
    pub text: &'static str,
    /// Topic opened by the "Learn more" button.
    pub topic: &'static str,
    /// Wording for the compact (iPad split view, phone) layout, where the sliders live in the drawer.
    pub compact_text: Option<&'static str>,
}

pub const STEPS: &[Step] = &[
    Step {
        title: "1  Start from an aircraft class",
        text: "Pick New project on the start screen (a short wizard, or straight from a class preset: fighter, trainer, transport, bomber, patrol, UAS, light). Every value is an editable starting point, so change anything you like.",
        topic: "guide.workflow",
        compact_text: None,
    },
    Step {
        title: "2  Follow the stages",
        text: "The bar under the title runs Define, Size, Optimize, Configure, Analyze, Deliver. Click a stage to see its tabs. A mark on a stage says whether the design is feasible or the optimizer result is out of date, and the bar at the bottom suggests the next step.",
        topic: "guide.workflow",
        compact_text: None,
    },
    Step {
        title: "3  Read the diagram, drag a slider",
        text: "In Size, each curve on the Constraint diagram is the smallest thrust loading a requirement allows. The design sits above the highest curve and left of the wing-loading limits. Change a requirement or a parameter and everything re-solves; the driving constraint tells you what to relax first.",
        topic: "diagram.reading",
        compact_text: Some("In Size, each curve on the Constraint diagram is the smallest thrust loading a requirement allows. Open the menu button at the top left for the sliders: change a requirement or a parameter and everything re-solves. The driving constraint tells you what to relax first."),
    },
    Step {
        title: "4  Optimize, then lay it out",
        text: "Optimize finds the best point under your constraints and shows trades, sensitivity and uncertainty. Configure draws the aircraft: layout, outer mold line, rotors and propellers. Analyze holds the detailed studies you switch on as Modules.",
        topic: "mdo.openmdao",
        compact_text: None,
    },
    Step {
        title: "5  Report, and never lose a change",
        text: "Deliver writes the report (PDF, Excel, HTML, CSV, JSON). Every edit is recorded in the project's edit history with your name and an optional reason, and Versions saves named snapshots you can compare side by side (Ctrl+Shift+S from any tab). Press the ? icons, or open the Guide, for the equations behind a number.",
        topic: "versions.overview",
        compact_text: None,
    },
];

/// Per-user config folder: APPDATA on Windows, XDG_CONFIG_HOME or ~/.config elsewhere, then `acd`.
/// `ACD_CONFIG_DIR` overrides it (tests, kiosks).
pub fn config_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ACD_CONFIG_DIR").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("acd"))
}

fn marker() -> Option<PathBuf> {
    config_dir().map(|d| d.join("tour_done"))
}

pub fn is_dismissed() -> bool {
    // The browser has no config folder, so the marker lives in localStorage (it used to show on every load).
    #[cfg(target_arch = "wasm32")]
    return crate::plat::web::local_get("avides.tour_done").is_some();
    #[cfg(not(target_arch = "wasm32"))]
    marker().is_some_and(|m| m.exists())
}

pub fn dismiss() {
    #[cfg(target_arch = "wasm32")]
    crate::plat::web::local_set("avides.tour_done", "1");
    if let Some(m) = marker() {
        if let Some(dir) = m.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(m, "1\n");
    }
}
