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
        title: "1  Pick a preset",
        text: "Start from an aircraft-class preset (fighter, trainer, transport, bomber, patrol, UAS, light) with Project > New from class. Every value is an editable starting point, so change anything you like.",
        topic: "guide.workflow",
        compact_text: None,
    },
    Step {
        title: "2  Read the diagram",
        text: "On the Constraint diagram tab each curve is the smallest thrust loading a requirement allows. The design must sit above the highest curve and to the left of the vertical wing-loading limits.",
        topic: "diagram.reading",
        compact_text: None,
    },
    Step {
        title: "3  Drag a slider",
        text: "Change a requirement or a parameter and the whole chain re-solves: curves, design point, masses. The driving constraint tells you what to relax first.",
        topic: "overview.kpi.driver",
        compact_text: Some("Open the menu button at the top left for the sliders. Change a requirement or a parameter and the whole chain re-solves: curves, design point, masses. The driving constraint tells you what to relax first."),
    },
    Step {
        title: "4  Open the 3D surface",
        text: "The 3D weight surface tab plots takeoff weight over wing loading and thrust loading. Its minimum lies on the constraint envelope. Drag to rotate, scroll to zoom, click to pick a point.",
        topic: "surface.reading",
        compact_text: None,
    },
    Step {
        title: "5  Run the trade studies",
        text: "On the Trade study tab choose two or more objectives to see which designs cannot be improved on one without losing on another. The Sensitivity tab shows which inputs drive the weight (tornado), carpet plots of any two inputs, and the weight growth factors.",
        topic: "trades.overview",
        compact_text: None,
    },
    Step {
        title: "6  Try the optimizer",
        text: "The OpenMDAO tab adds gradient-based optimization with constraint multipliers and sensitivities, for when you want to know why the design is where it is.",
        topic: "mdo.openmdao",
        compact_text: None,
    },
    Step {
        title: "7  Keep versions, export a report",
        text: "The Versions tab saves snapshots (Ctrl+Shift+S from any tab) and compares any two side by side: results, overlaid diagrams, changed inputs, and which change caused what. The Reports tab writes the solved design to HTML, CSV or JSON. Press the ? icons beside controls, or open the Guide, for the equations behind a number.",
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
