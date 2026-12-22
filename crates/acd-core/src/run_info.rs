//! Run manifest: what produced a result (P-FILE-02, plan R01).
//!
//! Records the tool version, a SHA-256 of the canonical project text, the units and the method,
//! so a saved result can be tied to the exact input and build that made it. The hash covers the
//! project as the app saves it (`toml::to_string_pretty`), so it ignores comments and layout in
//! the original file and changes when any field changes.

use crate::project::Project;
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RunInfo {
    /// Always `AVIDES`.
    pub tool: &'static str,
    /// Version of the build that solved (`CARGO_PKG_VERSION`).
    pub version: &'static str,
    /// Project file format version of the input.
    pub schema_version: u32,
    /// Lower-case hex SHA-256 of the canonical project text.
    pub input_sha256: String,
    /// Constraint formulation used for this solve (e.g. `mattingly`).
    pub method: String,
    /// Display unit system of the project (`si` or `imperial`).
    pub units: String,
}

impl RunInfo {
    pub fn for_project(p: &Project, method: crate::methods::Method) -> RunInfo {
        let text = toml::to_string_pretty(p).unwrap_or_default();
        let name = |v: serde_json::Value| v.as_str().unwrap_or("unknown").to_string();
        RunInfo {
            tool: "AVIDES",
            version: env!("CARGO_PKG_VERSION"),
            schema_version: p.schema_version,
            input_sha256: hex(&Sha256::digest(text.as_bytes())),
            method: name(serde_json::to_value(method).unwrap_or_default()),
            units: name(serde_json::to_value(p.units).unwrap_or_default()),
        }
    }

    /// Short identifier of this run, printed on every export: the first 12 hex digits of the
    /// SHA-256 of the input hash, the version and the method.
    pub fn run_id(&self) -> String {
        let text = format!("{}\n{}\n{}", self.input_sha256, self.version, self.method);
        hex(&Sha256::digest(text.as_bytes()))[..12].to_string()
    }

    /// One line for report footers and the Project card.
    pub fn one_line(&self) -> String {
        format!(
            "{} {} · input {} · {} · {}",
            self.tool,
            self.version,
            &self.input_sha256[..12],
            self.method,
            self.units
        )
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ex() -> Project {
        Project::from_toml(include_str!("../../../examples/class_transport.toml")).unwrap()
    }

    #[test]
    fn hash_is_stable_and_changes_with_one_field() {
        let p = ex();
        let a = RunInfo::for_project(&p, p.method);
        assert_eq!(a, RunInfo::for_project(&p, p.method));
        assert_eq!(a.input_sha256.len(), 64);
        let mut q = p.clone();
        q.name.push('x');
        assert_ne!(
            a.input_sha256,
            RunInfo::for_project(&q, q.method).input_sha256
        );
        assert_eq!(a.units, "imperial");
        assert_eq!(a.run_id().len(), 12);
        assert_ne!(a.run_id(), RunInfo::for_project(&q, q.method).run_id());
    }
}
