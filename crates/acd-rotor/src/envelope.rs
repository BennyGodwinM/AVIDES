//! Where the vertical-lift sizing has been compared with real aircraft (P-VTOL-08), the warnings
//! for designs outside it, and the record of what produced a result.
//!
//! The ranges are those of the three examples in `examples-vtol/` whose installed power is
//! published (V-22, AW609, S-76C++). Their masses are calibrated, so the check is of rotor radius
//! and installed power only; the S-76 tip speed and solidity are assumed values.

use crate::rotorcraft::{RotorRole, VtolKind, VtolProject};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const DISK_LOADING: (f64, f64) = (368.0, 1110.0);
pub const TIP_SPEED: (f64, f64) = (205.0, 241.0);
pub const SOLIDITY: (f64, f64) = (0.075, 0.105);

fn outside(x: f64, r: (f64, f64)) -> bool {
    !(x >= r.0 && x <= r.1)
}

pub fn warnings(p: &VtolProject) -> Vec<String> {
    let mut out = Vec::new();
    if !matches!(p.kind, VtolKind::Helicopter | VtolKind::Tiltrotor) {
        out.push(format!(
            "No {:?} aircraft with published power is among the comparisons; treat the result as \
             an extrapolation.",
            p.kind
        ));
    }
    if outside(p.disk_loading, DISK_LOADING) {
        out.push(format!(
            "Disk loading {:.0} N/m2 is outside the {:.0} to {:.0} N/m2 the sizing has been \
             compared over.",
            p.disk_loading, DISK_LOADING.0, DISK_LOADING.1
        ));
    }
    for r in p.rotors.iter().filter(|r| r.role != RotorRole::Cruise) {
        if outside(r.tip_speed, TIP_SPEED) {
            out.push(format!(
                "{}: tip speed {:.0} m/s is outside {:.0} to {:.0} m/s.",
                r.name, r.tip_speed, TIP_SPEED.0, TIP_SPEED.1
            ));
        }
        if outside(r.solidity, SOLIDITY) {
            out.push(format!(
                "{}: solidity {:.3} is outside {:.3} to {:.3}.",
                r.name, r.solidity, SOLIDITY.0, SOLIDITY.1
            ));
        }
    }
    out
}

/// What produced a result.
#[derive(Clone, Debug, Serialize)]
pub struct RunRecord {
    pub avides_version: &'static str,
    /// SHA-256 of the vertical-lift inputs as the app reads them.
    pub inputs_sha256: String,
}

impl RunRecord {
    pub fn of(p: &VtolProject) -> RunRecord {
        let text = serde_json::to_string(p).unwrap_or_default();
        RunRecord {
            avides_version: env!("CARGO_PKG_VERSION"),
            inputs_sha256: Sha256::digest(text.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        }
    }

    pub fn line(&self) -> String {
        format!(
            "AVIDES {} | inputs sha256: {}",
            self.avides_version, self.inputs_sha256
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(t: &str) -> VtolProject {
        VtolProject::from_toml(t).unwrap()
    }

    #[test]
    fn the_compared_aircraft_are_inside_the_ranges() {
        for t in [
            include_str!("../../../examples-vtol/v22_osprey.toml"),
            include_str!("../../../examples-vtol/aw609.toml"),
            include_str!("../../../examples-vtol/s76.toml"),
        ] {
            let p = load(t);
            assert!(warnings(&p).is_empty(), "{}: {:?}", p.name, warnings(&p));
        }
    }

    #[test]
    fn a_design_outside_warns_and_the_record_follows_the_inputs() {
        let mut p = load(include_str!("../../../examples-vtol/v22_osprey.toml"));
        let a = RunRecord::of(&p).inputs_sha256;
        p.disk_loading = 2000.0;
        assert!(warnings(&p)[0].contains("Disk loading 2000"));
        assert_ne!(a, RunRecord::of(&p).inputs_sha256);
    }
}
