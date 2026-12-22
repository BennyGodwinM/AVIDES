//! Requirement targets for the technical performance measures tracked across baselines (P-VER-03).
//! They are the values the design is judged against; no analysis reads them.

use crate::units::{Length, Mass};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Targets {
    /// Takeoff mass must not exceed this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_takeoff_mass: Option<Mass>,
    /// Empty mass must not exceed this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_empty_mass: Option<Mass>,
    /// Cost per aircraft (USD, Raymer DAPCA IV) must not exceed this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_unit_cost: Option<f64>,
    /// Mission cruise range must be at least this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_range: Option<Length>,
}
