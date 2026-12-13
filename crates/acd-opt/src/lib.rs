#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::needless_range_loop)] // `!(x > y)` is deliberate: NaN must fail.

//! Pure-Rust optimizer for acd projects: an SLSQP-style solver ([`slsqp`]) and the
//! constraint-diagram sizing problem ([`problem`]) with post-optimal analysis ([`run`]).
//! No Python, no C dependencies; builds for iOS.
pub mod linalg;
pub mod problem;
pub mod run;
pub mod sens;
pub mod slsqp;
pub mod summary;

pub use problem::OptError;
pub use run::run;
pub use summary::summary_text;
