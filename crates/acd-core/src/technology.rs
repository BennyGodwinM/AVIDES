//! Technology factors and weight-growth margin (`[technology]` project section).
//!
//! Three multipliers scale the structural (wing), propulsion (engine) and systems (the "other
//! empty" fixed fraction) masses, and a growth margin adds a fraction of the empty weight on top.
//!
//! Sources, Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., Ch. 15 (the book text was
//! checked; the PDF page was not available to render):
//!
//! * Section 15.3 and Table 15.4 ("Weights Estimation Fudge Factors"): advanced composites
//!   multiply wing weight by 0.85 to 0.90, tails by 0.83 to 0.88 and fuselage/nacelle by 0.90 to
//!   0.95 (approximations only). Statistical weights are multiplied by such a factor "if
//!   appropriate" for a technology adjustment.
//! * Section 15.3 (group weight statement, MIL-STD-1374 / SAWE-8): "we often add an empty weight
//!   allowance of 3-15 percent ... to allow for future weight growth and requirements creep. This
//!   margin gets summed into empty weight." A further 5 percent may be added for unknown-unknowns.
//! * Raymer Fig. 15.4: 5 percent first-year empty-weight growth was common in the past, under 2
//!   percent for normal designs today.
//! * Nicolai and Carichner, *Fundamentals of Aircraft and Airship Design* Vol. 1, Ch. 20: the
//!   Lockheed Martin Skunk Works carries a 6 percent margin on empty weight.
//!
//! The propulsion factor has no book value behind it: it is a user placeholder (for example an
//! engine specific-weight improvement). An engine SFC improvement is not modelled here; edit the
//! mission `sfc` values instead.

use serde::{Deserialize, Serialize};

/// `[technology]` section. Every field defaults to "no change" (factors 1, margin 0).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Technology {
    /// Multiplier on wing structural mass (composites: Raymer Table 15.4, 0.85 to 0.90).
    #[serde(default = "one")]
    pub structure_factor: f64,
    /// Multiplier on engine / propulsion mass (placeholder; no book value).
    #[serde(default = "one")]
    pub propulsion_factor: f64,
    /// Multiplier on the systems, fuselage and other fixed-fraction mass.
    #[serde(default = "one")]
    pub systems_factor: f64,
    /// Weight-growth margin as a fraction of the empty weight (Raymer: 0.03 to 0.15).
    #[serde(default)]
    pub growth_margin: f64,
}

fn one() -> f64 {
    1.0
}

impl Default for Technology {
    fn default() -> Self {
        Technology {
            structure_factor: 1.0,
            propulsion_factor: 1.0,
            systems_factor: 1.0,
            growth_margin: 0.0,
        }
    }
}

impl Technology {
    pub fn is_identity(&self) -> bool {
        *self == Technology::default()
    }

    /// True when a component multiplier is not 1 (the statistical weight models ignore these).
    pub fn has_component_factors(&self) -> bool {
        self.structure_factor != 1.0 || self.propulsion_factor != 1.0 || self.systems_factor != 1.0
    }

    pub fn check(&self) -> Result<(), String> {
        for (n, v) in [
            ("structure_factor", self.structure_factor),
            ("propulsion_factor", self.propulsion_factor),
            ("systems_factor", self.systems_factor),
        ] {
            if !(v > 0.0 && v <= 2.0) {
                return Err(format!("technology.{n} must be in (0, 2], got {v}"));
            }
        }
        if !(self.growth_margin >= 0.0 && self.growth_margin <= 0.5) {
            return Err(format!(
                "technology.growth_margin must be in [0, 0.5], got {}",
                self.growth_margin
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_identity_and_valid() {
        let t = Technology::default();
        assert!(t.is_identity() && !t.has_component_factors());
        t.check().unwrap();
    }

    #[test]
    fn rejects_bad_values() {
        let t = Technology {
            growth_margin: 0.8,
            ..Default::default()
        };
        assert!(t.check().is_err());
        let t = Technology {
            structure_factor: 0.0,
            ..Default::default()
        };
        assert!(t.check().is_err());
        let t = Technology {
            structure_factor: f64::NAN,
            ..Default::default()
        };
        assert!(t.check().is_err());
    }
}
