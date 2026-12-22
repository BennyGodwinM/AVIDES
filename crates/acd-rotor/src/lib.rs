//! Rotorcraft and tilt-rotor domain, split from `acd-core` as the pilot of the domain-crate plan.
//! `acd-core` re-exports these modules, so `acd_core::rotorcraft` and friends keep working.

pub use acd_atmosphere as atmosphere;

pub mod envelope;
pub mod ndarc_weights;
pub mod rotor_requirements;
pub mod rotorcraft;
pub mod rotorcraft_ext;
pub mod rotorcraft_oml;
