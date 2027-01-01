//! Structures, loads and aeroelastics, split from `acd-core`. `acd-core` re-exports these modules,
//! so `acd_core::structures`, `acd_core::loads` and `acd_core::aeroelastics` keep working.

pub use acd_atmosphere as atmosphere;

pub mod aeroelastics;
pub mod detail;
pub mod loads;
pub mod structures;
pub mod truss;
