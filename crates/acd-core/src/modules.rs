//! Project modules: which optional parts of the app apply to a design.
//!
//! A conventional fighter has no use for vertical-lift plots and a light single has no use for a
//! supersonic area-rule study, so the app shows only the modules that apply. The set is inferred
//! from what the project contains (lift system, propulsion, studies present) and can be changed
//! on purpose with the optional `[modules]` table, which the new-project wizard also fills in:
//!
//! ```toml
//! [modules]
//! enabled = ["vertical_lift"]   # show even though the project does not imply it
//! disabled = ["supersonic"]     # hide even though the project implies it
//! ```

use crate::project::Project;
use crate::propulsion::Propulsion;
use serde::{Deserialize, Serialize};

/// An optional part of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Module {
    /// Rotorcraft, tilt-rotor, lift-plus-cruise and vectored-thrust tools (Vertical lift tab).
    VerticalLift,
    /// Propeller design and acoustics (Propeller tab).
    Propeller,
    /// Area rule, wave drag and the supersonic study.
    Supersonic,
    /// Solar, electric and hybrid energy studies (Energy tab).
    Electric,
}

impl Module {
    pub const ALL: [Module; 4] = [
        Module::VerticalLift,
        Module::Propeller,
        Module::Supersonic,
        Module::Electric,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Module::VerticalLift => "Vertical lift",
            Module::Propeller => "Propeller",
            Module::Supersonic => "Supersonic",
            Module::Electric => "Electric and solar energy",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            Module::VerticalLift => "Rotors, tilt-rotors, lift-plus-cruise and thrust vectoring: disk loading, hover and transition.",
            Module::Propeller => "Propeller blade design, performance and noise.",
            Module::Supersonic => "Area rule, wave drag and the Mach drag rise.",
            Module::Electric => "Battery, motor and solar-array energy balance.",
        }
    }
}

/// The `[modules]` table: overrides on top of what the project implies.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModulesSpec {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enabled: Vec<Module>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled: Vec<Module>,
}

impl ModulesSpec {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_empty() && self.disabled.is_empty()
    }
}

/// True when the project's own content implies the module (ignoring `[modules]`).
pub fn implied(p: &Project, m: Module) -> bool {
    use crate::layout::LiftSystem;
    match m {
        Module::VerticalLift => matches!(
            p.layout.lift_system,
            LiftSystem::LiftPlusCruise | LiftSystem::Tiltrotor | LiftSystem::VectoredThrust
        ),
        Module::Propeller => matches!(p.propulsion, Propulsion::Propeller { .. }),
        Module::Supersonic => {
            p.supersonic.is_some()
                || p.constraints
                    .iter()
                    .filter(|c| c.enabled)
                    .any(|c| c.flight_mach().is_some_and(|m| m >= 1.2))
        }
        Module::Electric => p.solar.is_some() || p.powertrain.is_some(),
    }
}

/// Whether the module is on for this project: an explicit choice wins, else what the project implies.
pub fn is_on(p: &Project, m: Module) -> bool {
    match &p.modules {
        Some(s) if s.disabled.contains(&m) => false,
        Some(s) if s.enabled.contains(&m) => true,
        _ => implied(p, m),
    }
}

/// Turn a module on or off on purpose; a choice that matches the inference is dropped again.
pub fn set(p: &mut Project, m: Module, on: bool) {
    let mut spec = p.modules.take().unwrap_or_default();
    spec.enabled.retain(|x| *x != m);
    spec.disabled.retain(|x| *x != m);
    if on != implied(p, m) {
        if on {
            spec.enabled.push(m);
        } else {
            spec.disabled.push(m);
        }
    }
    p.modules = if spec.is_empty() { None } else { Some(spec) };
}

/// The new-project wizard's answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiftChoice {
    WingOnly,
    TiltOrLiftCruise,
    Helicopter,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerChoice {
    Jet,
    Prop,
    Electric,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedChoice {
    Subsonic,
    Supersonic,
}

/// Modules the wizard answers switch on.
pub fn from_wizard(lift: LiftChoice, power: PowerChoice, speed: SpeedChoice) -> ModulesSpec {
    let mut enabled = vec![];
    let mut disabled = vec![];
    let mut put = |m: Module, on: bool| {
        if on {
            enabled.push(m)
        } else {
            disabled.push(m)
        }
    };
    put(Module::VerticalLift, lift != LiftChoice::WingOnly);
    put(
        Module::Propeller,
        power != PowerChoice::Jet || lift == LiftChoice::Helicopter,
    );
    put(Module::Supersonic, speed == SpeedChoice::Supersonic);
    put(Module::Electric, power == PowerChoice::Electric);
    ModulesSpec { enabled, disabled }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(name: &str) -> Project {
        let p = format!("{}/../../examples/{name}.toml", env!("CARGO_MANIFEST_DIR"));
        Project::from_toml(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn fighter_has_no_vertical_lift() {
        let p = load("fighter");
        assert!(!is_on(&p, Module::VerticalLift));
        assert!(!is_on(&p, Module::Propeller));
        assert!(is_on(&p, Module::Supersonic));
    }

    #[test]
    fn tiltrotor_has_vertical_lift_and_override_works() {
        let mut p = load("layout_vtol_tiltrotor");
        assert!(is_on(&p, Module::VerticalLift));
        set(&mut p, Module::VerticalLift, false);
        assert!(!is_on(&p, Module::VerticalLift));
        set(&mut p, Module::VerticalLift, true);
        assert!(p.modules.is_none());
    }

    #[test]
    fn enable_on_purpose_round_trips() {
        let mut p = load("fighter");
        set(&mut p, Module::VerticalLift, true);
        let t = toml::to_string(&p).unwrap();
        assert!(t.contains("[modules]"));
        assert!(is_on(
            &Project::from_toml(&t).unwrap(),
            Module::VerticalLift
        ));
    }
}
