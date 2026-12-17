//! Airfoil sections, a first-pass screening model, and constrained design.
//!
//! * [`geometry`]: NACA 4- and 5-digit sections and the CST parametrisation.
//! * [`panel`]: inviscid panel method (Hess-Smith).
//! * [`model`]: panel lift and moment plus viscous correlations for `cd0`, `cl_max`.
//! * [`inverse`]: design from a target pressure distribution (panel method, least squares over CST).
//! * [`design`]: constrained design over CST parameters after Campbell (NASA TP-3260, 1992).
//!
//! The aerodynamic estimates are screening-level (see [`model::ACCURACY`]); they are not a
//! substitute for XFOIL or CFD.
pub mod design;
pub mod geometry;
pub mod inverse;
pub mod linalg;
pub mod model;
pub mod panel;

#[derive(Debug, thiserror::Error)]
pub enum AirfoilError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, AirfoilError>;
