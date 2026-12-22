//! Document marking (P-REP-03): the classification text, distribution statement and export-control
//! notice a project prints on every exported report. AVIDES does not classify anything; the text is
//! whatever the person enters in `[marking]`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Marking {
    /// Banner text, for example a classification or handling marking.
    pub banner: String,
    /// Distribution statement.
    pub distribution: String,
    /// Export-control notice.
    pub export_control: String,
}

impl Marking {
    /// The one-line banner: the non-empty entries, on one line, joined with ` | `.
    pub fn line(&self) -> Option<String> {
        let parts: Vec<String> = [&self.banner, &self.distribution, &self.export_control]
            .iter()
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|s| !s.is_empty())
            .collect();
        (!parts.is_empty()).then(|| parts.join(" | "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_joins_only_filled_entries_on_one_line() {
        assert_eq!(Marking::default().line(), None);
        let m = Marking {
            banner: "UNCLASSIFIED\n".into(),
            export_control: "  Not  for export ".into(),
            ..Default::default()
        };
        assert_eq!(m.line().as_deref(), Some("UNCLASSIFIED | Not for export"));
    }
}
