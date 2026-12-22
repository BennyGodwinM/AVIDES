//! The Advanced switch. Off, the app shows what the six steps need; on, every tool. Nothing is
//! removed: a tool opened from a button or the command bar is shown either way.

use crate::stages::Stage;
use crate::Tab;
use acd_core::Project;
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// A project that already holds the inputs of an advanced tool opens with the switch on.
pub fn used_by(p: &Project) -> bool {
    p.uncertainty.is_some()
        || p.concepts.is_some()
        || p.qfd.is_some()
        || !p.decision.is_empty()
        || p.family.is_some()
        || p.component_weights.is_some()
        || !p.alt_mission.is_empty()
        || p.materials.is_some()
        || p.supersonic.is_some()
        || p.loads.is_some()
        || p.structures.is_some()
        || p.aeroelastics.is_some()
        || p.subsystems.is_some()
        || p.performance.is_some()
        || p.solar.is_some()
        || p.powertrain.is_some()
        || !p.stores.is_empty()
        || p.ir_signature.is_some()
        || p.survivability.is_some()
        || p.carrier.is_some()
        || !matches!(p.weight_model, acd_core::weights::WeightModel::Simple)
}

/// Whether a tab is only listed with the switch on.
pub fn only(tab: Tab) -> bool {
    Stage::of(tab) == Stage::Analyze
        || matches!(
            tab,
            Tab::Editor
                | Tab::Fleet
                | Tab::Surface
                | Tab::Pareto
                | Tab::Sensitivity
                | Tab::Uncertainty
                | Tab::Surrogate
                | Tab::Studies
                | Tab::Builder
                | Tab::Propeller
                | Tab::Versions
        )
}

/// Whether a tab is listed: the open one always is.
pub fn lists(tab: Tab, open: Tab) -> bool {
    on() || tab == open || !only(tab)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_keeps_a_screen_when_off() {
        for st in Stage::ALL.into_iter().filter(|s| *s != Stage::Analyze) {
            assert!(!only(st.tabs()[0]), "{}", st.label());
        }
    }

    #[test]
    fn a_new_project_opens_with_the_switch_off() {
        for c in acd_core::library::AircraftClass::ALL {
            let p = acd_core::library::instantiate(c, &Default::default()).unwrap();
            assert!(!used_by(&p), "{}", c.id());
        }
    }
}
