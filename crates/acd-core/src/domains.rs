//! Domain groupings of the flat module list, for navigation and as the target of a future crate split.
//!
//! Every module stays where it is, so existing `acd_core::<module>` paths keep working. New code can use
//! `acd_core::domains::<domain>::<module>`. When a domain becomes its own crate, only this file and that
//! crate's `pub use` change for callers.

/// Aerodynamics and drag.
pub mod aero {
    pub use crate::{aero_buildup, aero_cfd, atmosphere, high_lift, supersonic};
}
/// Weights, balance, cost and materials.
pub mod weights {
    pub use crate::{
        balance, component_weights, cost, materials, ndarc_weights, structures_weight, weights,
    };
}
/// Propulsion and power.
pub mod propulsion {
    pub use crate::{engine_catalog, powertrain, propulsion, propulsion_install, solar};
}
/// Loads, structures and aeroelastics.
pub mod structures {
    pub use crate::{aeroelastics, loads, structures};
}
/// Rotorcraft and VTOL.
pub mod rotorcraft {
    pub use crate::{rotor_requirements, rotorcraft, rotorcraft_ext, rotorcraft_oml};
}
/// Constraint analysis, sizing, mission and optimization support.
pub mod sizing {
    pub use crate::{
        constraints, design_space, methods, mission, multimission, pareto, sizing, solve, trade,
    };
}
/// Requirements, compliance and decision support.
pub mod requirements {
    pub use crate::{
        carrier, checks, compliance, concepts, decisions, qfd, requirements, stores, survivability,
        technology,
    };
}
/// Layout, landing gear, subsystems and signatures.
pub mod layout {
    pub use crate::{ir_signature, landing_gear, layout, stability, subsystems};
}
/// Explanations, reports, project IO and help.
pub mod project_io {
    pub use crate::{
        depth, environment, explain, explain_mdo, family, infeasible, learn, library, performance,
        project, report, symbols, units,
    };
}
