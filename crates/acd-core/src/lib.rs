//! Aircraft constraint-diagram and sizing engine.
pub use acd_atmosphere as atmosphere;
pub use acd_rotor::{
    envelope as vtol_envelope, ndarc_weights, rotor_requirements, rotorcraft, rotorcraft_ext,
    rotorcraft_oml,
};
pub use acd_structures::{aeroelastics, detail, loads, structures};
pub use acd_units as units;
pub use acd_vehicle::{balance, landing_gear, materials, solar, stability, supersonic};

/// What the app's results are and are not (shown in Help, on reports and in the guide).
pub const NOTICE: &str =
    "AVIDES gives conceptual-design data and analysis, not certification compliance evidence.";

pub mod aero_buildup;
pub mod aero_cfd;
pub mod carrier;
pub mod checks;
pub mod compliance;
pub mod component_weights;
pub mod concepts;
pub mod configurations;
pub mod constraints;
pub mod cost;
pub mod decisions;
pub mod depth;
pub mod design_space;
pub mod domains;
pub mod draft;
pub mod engine_catalog;
pub mod environment;
pub mod explain;
pub mod explain_mdo;
pub mod family;
pub mod high_lift;
pub mod history;
pub mod infeasible;
pub mod ir_signature;
pub mod layout;
pub mod learn;
pub mod library;
pub mod manifest;
pub mod marking;
pub mod method_registry;
pub mod methods;
pub mod mission;
pub mod modules;
pub mod multimission;
pub mod net;
pub mod pareto;
pub mod performance;
pub mod powertrain;
pub mod process;
pub mod programme;
pub mod project;
pub mod propulsion;
pub mod propulsion_install;
pub mod qfd;
pub mod report;
pub mod requirements;
pub mod run_info;
pub mod sizing;
pub mod solve;
pub mod stores;
pub mod structures_weight;
pub mod subsystems;
pub mod survivability;
pub mod symbols;
pub mod targets;
pub mod technology;
pub mod trade;
pub mod weight_confidence;
pub mod weights;

pub use methods::Method;
pub use project::Project;
pub use solve::{
    bake_supersonic_feed, solve, solve_live, solve_methods, solve_methods_live, Solution,
};
