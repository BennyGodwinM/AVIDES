//! Aircraft layout and outer mold line (OML).
//!
//! `design` turns a sizing result into a complete airframe: wing and tail planforms and sections,
//! fuselage with compartments, engines and inlets, rotors, landing gear, internal fuel volume,
//! mass and balance with the wing placed for the requested static margin, and the area rule for
//! transonic and supersonic designs. The `export` module writes a 3-view drawing, STL, STEP and an
//! OpenVSP script from the same model.

#![allow(
    clippy::needless_late_init,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::needless_range_loop,
    clippy::collapsible_if,
    clippy::manual_range_contains,
    clippy::too_many_arguments,
    clippy::if_same_then_else,
    clippy::manual_clamp,
    clippy::type_complexity,
    unused_assignments,
    dead_code
)]

pub mod airfoil;
pub mod arearule;
pub mod blades;
pub mod config;
pub mod design;
pub mod export;
pub mod gear;
pub mod import;
pub mod inputs;
pub mod layouts;
pub mod mesh;
pub mod model;
pub mod prop;
pub mod rotors;
pub mod validity;
pub mod wing;

pub use design::{design, Design};
pub use inputs::{AircraftClass, OmlInputs, Overrides};
pub use model::*;
