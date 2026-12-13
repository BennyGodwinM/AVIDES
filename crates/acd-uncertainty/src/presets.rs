//! Ready-made distributions for the usual conceptual-design uncertainties. Presets only add the
//! inputs whose parameter exists in the project.

use crate::dist::Family;
use crate::model::available_parameters;
use crate::spec::{InputSpec, Spread};
use acd_core::Project;

#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    /// Parameter path suffix matched against the project's parameters.
    pub path: &'static str,
    pub family: Family,
    /// Relative spread: sd for normal and lognormal, half width for uniform and triangular.
    pub spread: f64,
}

pub const PRESETS: &[Preset] = &[
    Preset { id: "cd0", label: "Zero-lift drag CD0", help: "Conceptual drag estimates are good to about 5 to 10 percent; 7 percent here.", path: "aero.cd0", family: Family::Normal, spread: 0.07 },
    Preset { id: "k1", label: "Induced drag factor k1", help: "Oswald efficiency is uncertain to a few percent; 5 percent here.", path: "aero.k1", family: Family::Normal, spread: 0.05 },
    Preset { id: "clmax_clean", label: "Clean CLmax", help: "Maximum lift of a clean wing, 5 percent.", path: "aero.cl_max_clean", family: Family::Normal, spread: 0.05 },
    Preset { id: "clmax_to", label: "Takeoff CLmax", help: "Flapped maximum lift in the takeoff setting, 6 percent.", path: "aero.cl_max_takeoff", family: Family::Normal, spread: 0.06 },
    Preset { id: "clmax_ld", label: "Landing CLmax", help: "Flapped maximum lift in the landing setting, 6 percent.", path: "aero.cl_max_landing", family: Family::Normal, spread: 0.06 },
    Preset { id: "eta", label: "Propeller efficiency", help: "Cruise propeller efficiency, 3 percent (capped at 1).", path: "propulsion.eta", family: Family::Normal, spread: 0.03 },
    Preset { id: "throttle_ratio", label: "Throttle ratio", help: "Engine throttle ratio (lapse model), 3 percent.", path: "propulsion.throttle_ratio", family: Family::Normal, spread: 0.03 },
    Preset { id: "payload", label: "Payload", help: "Payload and crew mass, uniform within plus or minus 5 percent.", path: "masses.payload", family: Family::Uniform, spread: 0.05 },
    Preset { id: "fixed_fraction", label: "Fixed weight fraction", help: "Fuselage, systems and tail fraction of takeoff mass, 5 percent.", path: "masses.fixed_fraction", family: Family::Normal, spread: 0.05 },
    Preset { id: "wing_mass", label: "Wing mass per area", help: "Wing structural mass per unit area, 8 percent.", path: "masses.wing_mass_per_area", family: Family::Normal, spread: 0.08 },
    Preset { id: "engine_specific", label: "Engine specific thrust (T/W of engine)", help: "Installed engine thrust-to-weight, 6 percent.", path: "masses.engine_specific", family: Family::Normal, spread: 0.06 },
    Preset { id: "empty_fraction", label: "Empty-weight fraction (statistical models)", help: "Scales We/W0 of the Raymer and Roskam regressions; regression scatter is about 5 percent.", path: "weight_model.empty_fraction_factor", family: Family::Normal, spread: 0.05 },
    Preset { id: "reserve", label: "Fuel reserve factor", help: "Reserve and trapped fuel allowance, triangular up to plus 4 percent.", path: "masses.fuel_reserve_factor", family: Family::Triangular, spread: 0.04 },
];

/// Per-segment presets: SFC of every cruise and loiter segment, 5 percent lognormal.
fn sfc_inputs(p: &Project) -> Vec<InputSpec> {
    available_parameters(p)
        .into_iter()
        .filter(|(n, _)| n.starts_with("mission.") && n.ends_with(".sfc"))
        .map(|(n, _)| {
            let mut i = InputSpec::new(&n, Family::Lognormal);
            i.sd = Some(0.05);
            i
        })
        .collect()
}

fn build(pr: &Preset) -> InputSpec {
    let mut i = InputSpec::new(pr.path, pr.family);
    i.spread = Spread::Relative;
    match pr.family {
        Family::Normal | Family::Lognormal => i.sd = Some(pr.spread),
        Family::Uniform => i.half_width = Some(pr.spread),
        Family::Triangular => {
            i.low = Some(0.0);
            i.high = Some(pr.spread);
            i.mode = Some(0.0);
        }
    }
    i
}

/// The preset inputs that apply to this project (parameter exists), plus the SFC of each mission segment.
pub fn default_inputs(p: &Project) -> Vec<InputSpec> {
    let have: Vec<String> = available_parameters(p)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    let mut out: Vec<InputSpec> = PRESETS
        .iter()
        .filter(|pr| have.iter().any(|h| h == pr.path))
        .filter(|pr| {
            !(pr.path == "weight_model.empty_fraction_factor" && p.weight_model.is_simple())
        })
        .map(build)
        .collect();
    // aero.cd0 / aero.k1 are overridden by buildups; those presets would be rejected, so drop them.
    if p.aero_cfd.is_some() || p.aero_buildup.is_some() {
        out.retain(|i| i.name != "aero.cd0" && i.name != "aero.k1");
        if p.aero_cfd.is_some() {
            for (path, rel) in [("aero_cfd.cd0", 0.07), ("aero_cfd.k1", 0.05)] {
                let mut i = InputSpec::new(path, Family::Normal);
                i.sd = Some(rel);
                out.insert(0, i);
            }
        }
    }
    out.extend(sfc_inputs(p));
    out
}

pub fn preset_input(id: &str) -> Option<InputSpec> {
    PRESETS.iter().find(|p| p.id == id).map(build)
}
