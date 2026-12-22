//! Propeller design and analysis.
//!
//! * [`polar`]: airfoil section data (parametric model or a table such as an XFOIL polar).
//! * [`blade`]: blade geometry (chord, twist, thickness along the radius).
//! * [`bemt`]: blade-element-momentum analysis with Prandtl tip and hub loss.
//! * [`design`]: Adkins-Liebeck minimum-induced-loss design for a thrust or power target.
//! * [`maps`]: efficiency maps over advance ratio and pitch, constant-speed (variable pitch) trim.
//! * [`acoustics`]: tonal (loading and thickness) noise, broadband noise, A-weighting, metrics.
//!
//! Everything is SI unless a name says otherwise (`rpm`, `*_deg`).
pub mod acoustics;
pub mod analysis;
pub mod bemt;
pub mod blade;
pub mod config;
pub mod design;
pub mod envelope;
pub mod export;
pub mod maps;
pub mod polar;
pub mod sweep;

pub use bemt::{solve, Condition, Performance};
pub use blade::{Blade, Propeller, Station};
pub use polar::Polar;

/// Errors returned by the propeller module.
#[derive(Debug, thiserror::Error)]
pub enum PropError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Parse(String),
    #[error("no solution: {0}")]
    NoSolution(String),
}

pub type Result<T> = std::result::Result<T, PropError>;
