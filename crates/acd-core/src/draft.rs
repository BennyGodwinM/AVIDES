//! Draft projects: a new project starts without the user's own numbers.
//!
//! The solver needs a complete project, so a new project is built from an aircraft-class preset,
//! but none of its values count as the user's. [`Draft`] records which values are still the
//! class's assumed starting values (`defaults`, JSON pointers into the project) and which inputs
//! the user must give before the design is sized (`required`). The app shows the assumed values
//! with a "default" badge, hides results until `required` is empty, and the report lists what was
//! assumed. Editing a field removes it from `defaults` ([`Draft::mark_set`]).
//!
//! ```toml
//! [draft]
//! class = "light"
//! defaults = ["/aero/cd0", "/aero/k1"]
//! required = ["/masses/payload"]
//! ```

use crate::library::AircraftClass;
use crate::project::Project;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    /// Class id the starting values came from (`library::AircraftClass::id`).
    #[serde(default)]
    pub class: String,
    /// JSON pointers of values still at the class's assumed starting value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub defaults: Vec<String>,
    /// JSON pointers of inputs the user must set before the design can be sized.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required: Vec<String>,
}

/// Sections whose numbers are listed as assumed starting values.
const SECTIONS: [&str; 6] = [
    "aero",
    "propulsion",
    "masses",
    "mission",
    "constraints",
    "sweep",
];

fn leaves(v: &Value, ptr: &mut String, out: &mut Vec<String>) {
    match v {
        Value::Number(_) => out.push(ptr.clone()),
        Value::Object(m) => {
            for (k, x) in m {
                let n = ptr.len();
                ptr.push('/');
                ptr.push_str(k);
                leaves(x, ptr, out);
                ptr.truncate(n);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                let n = ptr.len();
                ptr.push_str(&format!("/{i}"));
                leaves(x, ptr, out);
                ptr.truncate(n);
            }
        }
        _ => {}
    }
}

impl Draft {
    /// The draft of a project just built from `class`: every number in the main sections is an
    /// assumed value except the required inputs, which the user must give.
    pub fn from_class(class: AircraftClass, p: &Project) -> Draft {
        let json = serde_json::to_value(p).unwrap_or(Value::Null);
        let mut required = vec!["/masses/payload".to_string()];
        if let Some(i) = p
            .mission
            .iter()
            .position(|s| matches!(s, crate::mission::Segment::Cruise { .. }))
        {
            required.push(format!("/mission/{i}/range"));
        }
        let mut defaults = Vec::new();
        for s in SECTIONS {
            if let Some(v) = json.get(s) {
                let mut ptr = format!("/{s}");
                leaves(v, &mut ptr, &mut defaults);
            }
        }
        defaults.retain(|d| !required.contains(d));
        Draft {
            class: class.id().to_string(),
            defaults,
            required,
        }
    }

    /// Human label of a required input.
    pub fn label(ptr: &str) -> &'static str {
        if ptr == "/masses/payload" {
            "Payload mass"
        } else if ptr.ends_with("/range") {
            "Design range"
        } else {
            "Required input"
        }
    }

    /// The user set this value: it no longer counts as assumed or required.
    pub fn mark_set(&mut self, ptr: &str) {
        self.defaults.retain(|d| d != ptr);
        self.required.retain(|d| d != ptr);
    }

    pub fn is_default(&self, ptr: &str) -> bool {
        self.defaults.iter().any(|d| d == ptr)
    }

    pub fn is_required(&self, ptr: &str) -> bool {
        self.required.iter().any(|d| d == ptr)
    }

    /// True while inputs are still missing, so the design is not sized yet.
    pub fn pending(&self) -> bool {
        !self.required.is_empty()
    }

    /// The assumed values as `(pointer, value)` for the report, in project order.
    pub fn assumed(&self, p: &Project) -> Vec<(String, f64)> {
        let json = serde_json::to_value(p).unwrap_or(Value::Null);
        self.defaults
            .iter()
            .filter_map(|d| Some((d.clone(), json.pointer(d)?.as_f64()?)))
            .collect()
    }

    /// Class label for hints, e.g. "Light utility".
    pub fn class_label(&self) -> String {
        AircraftClass::from_id(&self.class)
            .map(|c| c.label().to_string())
            .unwrap_or_else(|| self.class.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{instantiate, AircraftClass, Params};

    #[test]
    fn new_draft_lists_assumed_values_and_required_inputs() {
        let p = instantiate(AircraftClass::Light, &Params::default()).unwrap();
        let d = Draft::from_class(AircraftClass::Light, &p);
        assert!(d.pending());
        assert!(d.required.contains(&"/masses/payload".to_string()));
        assert!(d.is_default("/aero/cd0"));
        assert!(!d.is_default("/masses/payload"));
        assert!(d
            .assumed(&p)
            .iter()
            .any(|(k, v)| k == "/aero/cd0" && *v > 0.0));
    }

    #[test]
    fn setting_a_value_removes_it() {
        let p = instantiate(AircraftClass::Light, &Params::default()).unwrap();
        let mut d = Draft::from_class(AircraftClass::Light, &p);
        d.mark_set("/aero/cd0");
        d.mark_set("/masses/payload");
        assert!(!d.is_default("/aero/cd0"));
        assert!(d.required.iter().all(|r| r != "/masses/payload"));
    }
}
