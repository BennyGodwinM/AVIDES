//! A drag polar taken from a CFD run (the SU2 tool) and used as the sizing polar.
//!
//! `[aero_cfd]` replaces `aero.cd0` and `aero.k1` (and wins over `[aero_buildup]`); the lift
//! limits, `k2` and the takeoff flap drag still come from `[aero]`. The values are the output
//! of `acd tools run su2` (keys `cd0` and `k1`), so a CFD result is carried into the constraint
//! diagram and the optimizer without retyping.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AeroCfd {
    /// Zero-lift drag coefficient from the CFD polar.
    pub cd0: f64,
    /// Induced-drag factor k1 (CD = cd0 + k1 CL^2).
    pub k1: f64,
    /// Lift-curve slope per degree, recorded for reference.
    #[serde(default)]
    pub cl_alpha_per_deg: Option<f64>,
    /// Free text: which run produced the numbers.
    #[serde(default)]
    pub source: String,
}

impl AeroCfd {
    pub fn validate(&self) -> Result<(), String> {
        if !(self.cd0 > 0.0 && self.cd0 < 1.0 && self.k1 > 0.0 && self.k1 < 2.0) {
            return Err("[aero_cfd] needs 0 < cd0 < 1 and 0 < k1 < 2".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_nonsense() {
        let a = AeroCfd {
            cd0: 0.02,
            k1: 0.05,
            cl_alpha_per_deg: None,
            source: String::new(),
        };
        assert!(a.validate().is_ok());
        assert!(AeroCfd {
            cd0: -1.0,
            ..a.clone()
        }
        .validate()
        .is_err());
        assert!(AeroCfd { k1: 0.0, ..a }.validate().is_err());
    }
}
