//! Who a design is for (P-START-01): programme, organisation, market and the regulatory basis the
//! team works to. Recorded with the project; no analysis reads it and nothing is checked against it.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Market {
    Defense,
    Commercial,
}

impl Market {
    pub const ALL: [Market; 2] = [Market::Defense, Market::Commercial];
    pub fn label(self) -> &'static str {
        match self {
            Market::Defense => "Defense",
            Market::Commercial => "Commercial",
        }
    }
}

/// Regulatory bases offered by the app; a file may name another.
pub const BASES: [&str; 9] = [
    "14 CFR Part 23",
    "14 CFR Part 25",
    "14 CFR Part 27",
    "14 CFR Part 29",
    "EASA CS-23",
    "EASA CS-25",
    "EASA SC-VTOL",
    "FAA powered-lift",
    "SORA",
];

/// The `[programme]` table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Programme {
    /// Programme name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub programme: String,
    /// Author or organisation.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub organisation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub market: Option<Market>,
    /// Regulatory basis; none unless someone picks one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub basis: Option<String>,
}

impl Programme {
    pub fn is_empty(&self) -> bool {
        *self == Programme::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;

    #[test]
    fn the_table_is_saved_and_comes_back() {
        let mut p = Project::from_toml(include_str!("../../../examples/class_light.toml")).unwrap();
        assert_eq!(p.programme, None);
        assert!(!toml::to_string(&p).unwrap().contains("[programme]"));
        p.programme = Some(Programme {
            programme: "Demo".into(),
            market: Some(Market::Commercial),
            basis: Some(BASES[0].into()),
            ..Default::default()
        });
        let text = toml::to_string_pretty(&p).unwrap();
        assert!(text.contains("[programme]") && !text.contains("organisation"));
        assert_eq!(Project::from_toml(&text).unwrap().programme, p.programme);
    }
}
