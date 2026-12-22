//! Replayable run manifest (P-CLI-01): the input, the manifest of the run and its headline results
//! in one file, so the run can be repeated and compared later, on this machine or another.

use crate::project::Project;
use crate::run_info::RunInfo;
use crate::solve::{solve_with, Solution};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const FORMAT: &str = "avides-manifest/1";

/// Relative difference above which a replayed number is reported as different. Identical builds
/// reproduce bit for bit; this allows the last-digit differences of another platform's maths library.
pub const TOLERANCE: f64 = 1e-6;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    /// [`FORMAT`].
    pub format: String,
    pub run_id: String,
    pub info: Info,
    /// The project as AVIDES saves it; the hash in `info` is of this text.
    pub project: String,
    pub results: Results,
}

/// [`RunInfo`] with owned strings, so it can be read back.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Info {
    pub tool: String,
    pub version: String,
    pub schema_version: u32,
    pub input_sha256: String,
    pub method: String,
    pub units: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Results {
    /// SHA-256 of the whole solution as JSON, without its run manifest.
    pub solution_sha256: String,
    pub wing_loading_limit: Option<f64>,
    /// Absent when the run found no feasible design.
    pub design: Option<Design>,
}

/// The design point, SI units.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Design {
    pub wing_loading: f64,
    pub loading: f64,
    pub takeoff_mass: f64,
    pub empty_mass: f64,
    pub fuel_mass: f64,
    pub wing_area: f64,
    pub installed: f64,
    pub active: Vec<String>,
}

fn sha(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn results(s: &Solution) -> Results {
    let mut bare = s.clone();
    bare.run_info = None;
    Results {
        solution_sha256: sha(&serde_json::to_string(&bare).unwrap_or_default()),
        wing_loading_limit: Some(s.wing_loading_limit).filter(|x| x.is_finite()),
        design: s.design.as_ref().map(|d| Design {
            wing_loading: d.ws,
            loading: d.loading,
            takeoff_mass: d.sized.w0,
            empty_mass: d.sized.empty,
            fuel_mass: d.sized.fuel,
            wing_area: d.wing_area,
            installed: d.installed,
            active: d.active.clone(),
        }),
    }
}

impl Manifest {
    /// The manifest of a full solve of `p` (`s` must come from [`solve_with`]).
    pub fn new(p: &Project, s: &Solution) -> Result<Manifest, String> {
        let i = s
            .run_info
            .clone()
            .unwrap_or_else(|| RunInfo::for_project(p, p.method));
        Ok(Manifest {
            format: FORMAT.into(),
            run_id: i.run_id(),
            info: Info {
                tool: i.tool.into(),
                version: i.version.into(),
                schema_version: i.schema_version,
                input_sha256: i.input_sha256,
                method: i.method,
                units: i.units,
            },
            project: toml::to_string_pretty(p).map_err(|e| e.to_string())?,
            results: results(s),
        })
    }

    pub fn from_json(text: &str) -> Result<Manifest, String> {
        let m: Manifest =
            serde_json::from_str(text).map_err(|e| format!("not a run manifest: {e}"))?;
        if m.format != FORMAT {
            return Err(format!(
                "unsupported manifest format `{}` (this build reads {FORMAT})",
                m.format
            ));
        }
        Ok(m)
    }

    /// Run the manifest's project again and compare.
    pub fn replay(&self) -> Result<Replay, String> {
        let p = Project::from_toml(&self.project).map_err(|e| e.to_string())?;
        let method = serde_json::from_value(serde_json::Value::String(self.info.method.clone()))
            .map_err(|_| format!("unknown method `{}`", self.info.method))?;
        let now = Manifest::new(&p, &solve_with(&p, method))?;
        let mut differences = Vec::new();
        let mut notes = Vec::new();
        if now.info.input_sha256 != self.info.input_sha256 {
            differences.push(
                "input: the project text does not match its recorded hash (the file was edited, or this build saves projects differently)"
                    .to_string(),
            );
        }
        if now.info.version != self.info.version {
            notes.push(format!(
                "version: recorded with {}, replayed with {}",
                self.info.version, now.info.version
            ));
        }
        compare(&self.results, &now.results, &mut differences);
        Ok(Replay {
            exact: now.results.solution_sha256 == self.results.solution_sha256,
            differences,
            notes,
        })
    }
}

fn compare(then: &Results, now: &Results, out: &mut Vec<String>) {
    let mut num = |name: &str, a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(a), Some(b)) if (a - b).abs() <= TOLERANCE * a.abs().max(b.abs()) => {}
        (None, None) => {}
        (a, b) => {
            let text = |x: Option<f64>| x.map_or("none".to_string(), |v| v.to_string());
            out.push(format!(
                "{name}: recorded {}, replayed {}",
                text(a),
                text(b)
            ));
        }
    };
    num(
        "wing_loading_limit",
        then.wing_loading_limit,
        now.wing_loading_limit,
    );
    match (&then.design, &now.design) {
        (Some(a), Some(b)) => {
            for (name, x, y) in [
                ("wing_loading", a.wing_loading, b.wing_loading),
                ("loading", a.loading, b.loading),
                ("takeoff_mass", a.takeoff_mass, b.takeoff_mass),
                ("empty_mass", a.empty_mass, b.empty_mass),
                ("fuel_mass", a.fuel_mass, b.fuel_mass),
                ("wing_area", a.wing_area, b.wing_area),
                ("installed", a.installed, b.installed),
            ] {
                num(name, Some(x), Some(y));
            }
            if a.active != b.active {
                out.push(format!(
                    "active constraints: recorded {:?}, replayed {:?}",
                    a.active, b.active
                ));
            }
        }
        (None, None) => {}
        (a, _) => out.push(format!(
            "design: recorded {}, replayed the opposite",
            if a.is_some() {
                "a design point"
            } else {
                "no feasible design"
            }
        )),
    }
}

/// The outcome of [`Manifest::replay`].
#[derive(Clone, Debug, Serialize)]
pub struct Replay {
    /// The whole solution is bit for bit the recorded one.
    pub exact: bool,
    /// Differences beyond [`TOLERANCE`]; empty means the run was reproduced.
    pub differences: Vec<String>,
    pub notes: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solve::solve;

    fn made() -> Manifest {
        let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        Manifest::new(&p, &solve(&p)).unwrap()
    }

    #[test]
    fn a_manifest_replays_exactly_through_json() {
        let m = made();
        let back = Manifest::from_json(&serde_json::to_string_pretty(&m).unwrap()).unwrap();
        assert_eq!(back, m);
        let r = back.replay().unwrap();
        assert!(r.exact && r.differences.is_empty(), "{r:?}");
    }

    #[test]
    fn a_changed_result_or_input_is_reported() {
        let mut m = made();
        m.results.design.as_mut().unwrap().takeoff_mass *= 1.001;
        let r = m.replay().unwrap();
        assert!(r.differences.iter().any(|d| d.starts_with("takeoff_mass")));
        let mut m = made();
        m.project = m
            .project
            .replacen("Lightweight fighter", "Heavy fighter", 1);
        let r = m.replay().unwrap();
        assert!(
            r.differences.iter().any(|d| d.starts_with("input")),
            "{r:?}"
        );
        let mut m = made();
        m.format = "avides-manifest/99".into();
        assert!(Manifest::from_json(&serde_json::to_string(&m).unwrap()).is_err());
    }
}
