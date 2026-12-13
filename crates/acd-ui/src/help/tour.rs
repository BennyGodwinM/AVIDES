//! First-run quick tour and its "don't show again" marker file.

use std::path::PathBuf;

pub struct Step {
    pub title: &'static str,
    pub text: &'static str,
    /// Topic opened by the "Learn more" button.
    pub topic: &'static str,
}

pub const STEPS: &[Step] = &[
    Step {
        title: "1  Pick a preset",
        text: "Start from an aircraft-class preset (fighter, trainer, transport, bomber, patrol, UAS, light) with \"New from class\" in the left panel. Every value is an editable starting point, so change anything you like.",
        topic: "guide.workflow",
    },
    Step {
        title: "2  Read the diagram",
        text: "On the Constraint diagram tab each curve is the smallest thrust loading a requirement allows. The design must sit above the highest curve and to the left of the vertical wing-loading limits.",
        topic: "diagram.reading",
    },
    Step {
        title: "3  Drag a slider",
        text: "Change a requirement or a parameter and the whole chain re-solves: curves, design point, masses. The driving constraint tells you what to relax first.",
        topic: "overview.kpi.driver",
    },
    Step {
        title: "4  Open the 3D surface",
        text: "The 3D weight surface tab plots takeoff weight over wing loading and thrust loading. Its minimum lies on the constraint envelope. Drag to rotate, scroll to zoom, click to pick a point.",
        topic: "surface.reading",
    },
    Step {
        title: "5  Run the trade study",
        text: "On the Trade study tab choose two or more objectives to see which designs cannot be improved on one without losing on another.",
        topic: "pareto.trade_study",
    },
    Step {
        title: "6  Try the optimizer",
        text: "The OpenMDAO tab adds gradient-based optimization with constraint multipliers and sensitivities, for when you want to know why the design is where it is.",
        topic: "mdo.openmdao",
    },
    Step {
        title: "7  Compare with history",
        text: "The Aircraft database tab plots about 450 historical aircraft. Pick a class, choose the axes, and your design shows up as a star with its percentile among its peers. Treat the numbers as approximate.",
        topic: "fleet.database",
    },
    Step {
        title: "8  Export a report",
        text: "The Reports tab writes the solved design to HTML, CSV or JSON. Press the ? icons beside controls, or open the Guide, whenever you want the equations behind a number.",
        topic: "report.export",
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
    marker().is_some_and(|m| m.exists())
}

pub fn dismiss() {
    if let Some(m) = marker() {
        if let Some(dir) = m.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(m, "1\n");
    }
}
