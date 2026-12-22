//! Helpers shared by the textbook validation tests (see `tests/`).
//!
//! Every test cites the book, chapter, page and equation it reproduces. Book data are in US
//! customary units, so the helpers convert to the SI units used by `acd-core`.

pub mod benchmark;
pub mod dossier;

use acd_core::constraints::{Aero, Constraint, Limit};
use acd_core::methods::{self, Method};
use acd_core::propulsion::Propulsion;

pub const FT: f64 = 0.3048;
/// 1 lbf/ft2 in N/m2.
pub const PSF: f64 = 4.4482216152605 / 0.09290304;
pub const KT: f64 = 1852.0 / 3600.0;
pub const SLUG_FT3: f64 = 515.378818;
pub const G_FT: f64 = 32.174_048_6;

pub fn aero(cd0: f64, k1: f64, cl_max: f64) -> Aero {
    Aero {
        cd0,
        k1,
        k2: 0.0,
        cl_max_clean: cl_max,
        cl_max_takeoff: cl_max,
        cl_max_landing: cl_max,
        delta_cd0_takeoff: 0.0,
        wave: None,
        ground_effect_h_over_b: None,
    }
}

/// Build a constraint from a TOML snippet (same syntax as project files).
pub fn constraint(text: &str) -> Constraint {
    toml::from_str(text).unwrap_or_else(|e| panic!("bad constraint toml: {e}\n{text}"))
}

/// Required T/W (or P/W) of one constraint at `ws_psf` lbf/ft2 under the Mattingly method.
pub fn required(c: &Constraint, a: &Aero, p: &Propulsion, ws_psf: f64) -> f64 {
    match methods::evaluate(Method::Mattingly, c, a, p, ws_psf * PSF) {
        Limit::Loading(t) => t,
        other => panic!("expected a loading, got {other:?}"),
    }
}

/// Relative error helper with a readable message.
pub fn assert_rel(label: &str, got: f64, want: f64, tol: f64) {
    let err = (got - want).abs() / want.abs();
    assert!(
        err <= tol,
        "{label}: got {got:.5}, book {want:.5}, rel err {:.3}% > {:.3}%",
        err * 100.0,
        tol * 100.0
    );
}
