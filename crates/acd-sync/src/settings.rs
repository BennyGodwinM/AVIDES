//! Settings merge. The settings item is a JSON object `{ key: { "value": ..., "updated": unix_secs } }`.
//! Two versions merge key by key: the entry with the later `updated` wins. Ties are broken by comparing
//! the serialized value, so two devices that merge the same pair always agree. Deleting a key is not
//! supported (there are no tombstones): a key present on either side survives.

use crate::transport::SyncError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub value: serde_json::Value,
    pub updated: u64,
}

pub type Settings = BTreeMap<String, Setting>;

pub fn parse(text: &str) -> Result<Settings, SyncError> {
    if text.trim().is_empty() {
        return Ok(Settings::new());
    }
    serde_json::from_str(text)
        .map_err(|e| SyncError::Invalid(format!("settings are not valid: {e}")))
}

pub fn render(s: &Settings) -> String {
    let mut t = serde_json::to_string_pretty(s).expect("settings serialize");
    t.push('\n');
    t
}

fn value_text(s: &Setting) -> String {
    s.value.to_string()
}

pub fn merge(a: &Settings, b: &Settings) -> Settings {
    let mut out = a.clone();
    for (k, vb) in b {
        match out.get(k) {
            None => {
                out.insert(k.clone(), vb.clone());
            }
            Some(va) => {
                let take_b = vb.updated > va.updated
                    || (vb.updated == va.updated && value_text(vb) > value_text(va));
                if take_b {
                    out.insert(k.clone(), vb.clone());
                }
            }
        }
    }
    out
}

pub fn merge_text(a: &str, b: &str) -> Result<String, SyncError> {
    Ok(render(&merge(&parse(a)?, &parse(b)?)))
}

/// Set one key in a settings text (used by tools and tests to make a local edit).
pub fn set_key(
    text: &str,
    key: &str,
    value: serde_json::Value,
    now: u64,
) -> Result<String, SyncError> {
    let mut s = parse(text)?;
    s.insert(
        key.to_string(),
        Setting {
            value,
            updated: now,
        },
    );
    Ok(render(&s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn per_key_latest_wins_and_is_symmetric() {
        let a = set_key("", "theme", json!("dark"), 10).unwrap();
        let a = set_key(&a, "units", json!("si"), 10).unwrap();
        let b = set_key("", "theme", json!("light"), 20).unwrap();
        let b = set_key(&b, "font", json!("large"), 5).unwrap();
        let m1 = merge_text(&a, &b).unwrap();
        let m2 = merge_text(&b, &a).unwrap();
        assert_eq!(m1, m2);
        let m = parse(&m1).unwrap();
        assert_eq!(m["theme"].value, json!("light"));
        assert_eq!(m["units"].value, json!("si"));
        assert_eq!(m["font"].value, json!("large"));
    }

    #[test]
    fn tie_is_deterministic() {
        let a = set_key("", "k", json!("a"), 1).unwrap();
        let b = set_key("", "k", json!("b"), 1).unwrap();
        assert_eq!(merge_text(&a, &b).unwrap(), merge_text(&b, &a).unwrap());
    }

    #[test]
    fn bad_json_is_an_error() {
        assert!(parse("{nope").is_err());
    }
}
