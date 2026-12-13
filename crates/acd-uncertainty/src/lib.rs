#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::excessive_precision)]
//! Uncertainty analysis and robust design on top of the constraint-analysis solver.
//!
//! * [`spec`]: the typed `[uncertainty]` project table (inputs, distributions, correlations).
//! * [`dist`]: normal, lognormal, uniform and triangular distributions, optionally truncated.
//! * [`sampling`]: seeded, thread-count independent Monte Carlo and Latin hypercube sampling.
//! * [`study`]: run the samples through the solver and summarise (design mass distribution,
//!   constraint-driver probabilities, feasibility of a fixed design, envelope bands, sensitivities).
//! * [`robust`]: the (W/S, T/W) point that meets a reliability target at the lowest robust mass.
//!
//! See `docs/theory/uncertainty.md` for the method and its assumptions.

pub mod dist;
pub mod model;
pub mod presets;
pub mod robust;
pub mod sampling;
pub mod spec;
pub mod stats;
pub mod study;

pub use robust::{find as find_robust, RobustResult};
pub use spec::{
    Correlation, DesignPointSpec, InputSpec, RobustObjective, Sampling, Spread, UncertaintySpec,
};
pub use study::{run, Progress, RunOptions, StudyError, StudyResult};
