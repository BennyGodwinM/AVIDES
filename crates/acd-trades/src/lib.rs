#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::type_complexity)]
//! Trade studies on top of the sizing engine: one-at-a-time sensitivity (tornado), carpet plots,
//! takeoff-weight growth factors and generic design-of-experiments sweeps.
//!
//! Everything works on a [`acd_core::Project`] in SI units. Inputs are addressed by a string id
//! (see [`params`]); outputs are the [`Out`] metrics. Evaluations run in parallel with rayon and
//! report progress through [`Progress`] so a UI can show a bar and cancel.
pub mod carpet;
pub mod doe;
pub mod eval;
pub mod growth;
pub mod params;
pub mod tornado;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Shared progress and cancel flag for long evaluations.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Ordering::Relaxed);
        if t == 0 {
            0.0
        } else {
            self.done.load(Ordering::Relaxed) as f32 / t as f32
        }
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub(crate) fn start(p: Option<&Progress>, total: usize) {
        if let Some(p) = p {
            p.total.store(total, Ordering::Relaxed);
            p.done.store(0, Ordering::Relaxed);
        }
    }
    pub(crate) fn tick(p: Option<&Progress>) {
        if let Some(p) = p {
            p.done.fetch_add(1, Ordering::Relaxed);
        }
    }
    pub(crate) fn stopped(p: Option<&Progress>) -> bool {
        p.is_some_and(|p| p.cancelled())
    }
}

/// Errors from trade studies.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeError(pub String);

impl std::fmt::Display for TradeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for TradeError {}
impl From<String> for TradeError {
    fn from(s: String) -> Self {
        TradeError(s)
    }
}

pub use carpet::{carpet, AxisSpec, Carpet, CarpetCell, CarpetSpec, LimitSpec};
pub use doe::{doe, DoeAxis, DoeResult, DoeRow, DoeSpec, Sampling};
pub use eval::{evaluate, DesignMode, Out, Outputs};
pub use growth::{growth, Driver, Growth, GrowthFactor};
pub use params::{get_param, list_params, set_param, ParamInfo, DESIGN_LOADING, DESIGN_WS};
pub use tornado::{tornado, Effect, Tornado, TornadoEntry, TornadoOpts};
