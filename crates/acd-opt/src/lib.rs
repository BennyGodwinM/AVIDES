//! Pure-Rust constrained optimizer for the native MDO engine.
//!
//! [`slsqp::minimize`] is a sequential quadratic programming method in the SLSQP family:
//! damped BFGS Lagrangian Hessian, an elastic (always feasible) active-set QP subproblem, and an
//! L1 merit-function line search. It is written from scratch (no ported code), has no
//! dependencies, and works on iOS and any other target without subprocesses.
//!
//! Problems are `min f(x)` subject to `g(x) <= 0`, `h(x) = 0` and `lo <= x <= hi`.

pub mod fd;
pub mod nnls;
pub mod qp;
pub mod slsqp;
pub mod sobol;
pub mod surrogate;

pub use slsqp::{minimize, Options, Outcome, Problem, Status};
