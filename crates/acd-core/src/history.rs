//! Per-project edit history, stored in the project file as `[[history]]` entries.
//!
//! Each entry records who changed the design, when, what changed (readable old and new values)
//! and an optional reason. It also keeps the previous text of every top-level section it touched
//! (`before`), so the project can be put back exactly as it was before any entry by applying the
//! `before` parts of that entry and every later one, newest first.

use serde::{Deserialize, Serialize};

/// Entries kept in a project; the oldest are dropped beyond this.
pub const MAX_ENTRIES: usize = 400;

/// One changed value, as the user would read it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChangeRec {
    /// `takeoff: distance` or `aero.cd0`.
    pub label: String,
    /// Old and new value with units, or `(none)`.
    pub old: String,
    pub new: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Seconds since the Unix epoch (UTC).
    pub t: u64,
    /// Name of the person (Settings > General), or `unknown`.
    pub by: String,
    /// One line: `Takeoff weight 29,121 lb to 28,900 lb` or `4 changes in aero, masses`.
    pub summary: String,
    /// Why the change was made, written by the user (optional, editable later).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(default)]
    pub changes: Vec<ChangeRec>,
    /// Previous value of each top-level section this edit touched.
    #[serde(default, skip_serializing_if = "toml::Table::is_empty")]
    pub before: toml::Table,
    /// Sections that did not exist before this edit (removed again on revert).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub absent_before: Vec<String>,
}

/// A named or automatic version kept inside the project file (`[[snapshots]]`), so versions travel
/// with the file and through cloud sync. Mirrors `acd_versions::Snapshot`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EmbeddedSnapshot {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub created: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<String>,
    /// The project file text of that version.
    pub toml: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<toml::Value>,
    /// Present when the version is a locked baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<toml::Value>,
}

/// Drop the oldest entries beyond [`MAX_ENTRIES`].
pub fn trim(h: &mut Vec<HistoryEntry>) {
    if h.len() > MAX_ENTRIES {
        let n = h.len() - MAX_ENTRIES;
        h.drain(..n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_oldest() {
        let e = |t| HistoryEntry {
            t,
            by: "a".into(),
            summary: String::new(),
            why: String::new(),
            changes: vec![],
            before: Default::default(),
            absent_before: vec![],
        };
        let mut h: Vec<_> = (0..MAX_ENTRIES as u64 + 5).map(e).collect();
        trim(&mut h);
        assert_eq!(h.len(), MAX_ENTRIES);
        assert_eq!(h[0].t, 5);
    }
}
