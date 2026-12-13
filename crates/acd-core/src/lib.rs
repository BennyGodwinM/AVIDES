//! Aircraft constraint-diagram and sizing engine.
pub mod aero_buildup;
pub mod aero_cfd;
pub mod atmosphere;
pub mod component_weights;
pub mod constraints;
pub mod cost;
pub mod layout;
pub mod library;
pub mod methods;
pub mod mission;
pub mod pareto;
pub mod project;
pub mod propulsion;
pub mod report;
pub mod requirements;
pub mod rotor_requirements;
pub mod rotorcraft;
pub mod sizing;
pub mod solve;
pub mod stability;
pub mod stores;
pub mod survivability;
pub mod units;
pub mod weights;

pub use methods::Method;
pub use project::Project;
pub use solve::{solve, solve_methods, Solution};
