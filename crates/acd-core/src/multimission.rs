//! Multi-mission sizing envelope: one aircraft, several missions (ferry, strike, training ...).
//!
//! The primary `[[mission]]` list plus every `[[alt_mission]]` is sized at the same constraint
//! diagram design point (W/S and thrust or power loading from the primary solve), each with its
//! own payload and segment list. The aircraft takeoff weight is the maximum over the missions
//! (the "envelope"): that mission drives the design, the others have slack. The closure per
//! mission is the unchanged [`size_with`] one, so the numbers agree with a single-mission solve
//! of the same inputs at that design point.
//!
//! Method: the rule that the heaviest mission sets the design (each mission is closed with the
//! wing and engine scaled to its own takeoff weight, so wing area and installed thrust follow the
//! envelope weight). This is a bookkeeping rule rather than a book equation; the per-mission
//! closure is the Raymer Ch. 6 / Roskam Part I Ch. 2 fuel-fraction sizing already in `sizing.rs`.
//!
//! Limitations (first version): the design point is NOT re-optimised on the envelope, so if an
//! alternate mission is heavier than the primary one the best W/S for that mission may differ;
//! constraint requirements that depend on a mission-specific weight fraction (beta) are not
//! varied per mission; a heavier mission is reported as driving, not as a trade.

use crate::atmosphere::G0;
use crate::constraints::Aero;
use crate::layout::ResolvedLayout;
use crate::mission::Segment;
use crate::sizing::{size_with, Masses};
use crate::units::{Mass, Qty};
use crate::weights::WeightModel;
use serde::{Deserialize, Serialize};

/// One `[[alt_mission]]`: a named mission with its own payload and segments.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AltMission {
    pub name: String,
    /// Payload plus crew for this mission (default `masses.payload`).
    #[serde(default)]
    pub payload: Option<Mass>,
    /// Fuel reserve factor for this mission (default `masses.fuel_reserve_factor`).
    #[serde(default)]
    pub fuel_reserve_factor: Option<f64>,
    /// Segment list, same segment tables as `[[mission]]`.
    pub segments: Vec<Segment>,
}

/// Check the alternate missions when a project is read.
pub fn check(alts: &[AltMission]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for a in alts {
        if a.name.trim().is_empty() {
            return Err("alt_mission needs a name".into());
        }
        if !seen.insert(a.name.as_str()) {
            return Err(format!("alt_mission `{}` is defined twice", a.name));
        }
        if a.segments.is_empty() {
            return Err(format!(
                "alt_mission `{}` needs at least one segment",
                a.name
            ));
        }
        if let Some(p) = a.payload {
            if !(p.0.is_finite() && p.0 >= 0.0) {
                return Err(format!("alt_mission `{}`: payload must be >= 0", a.name));
            }
        }
        if let Some(r) = a.fuel_reserve_factor {
            if !(r.is_finite() && r >= 1.0) {
                return Err(format!(
                    "alt_mission `{}`: fuel_reserve_factor must be >= 1",
                    a.name
                ));
            }
        }
    }
    Ok(())
}

/// One row of the per-mission table.
#[derive(Clone, Debug, Serialize)]
pub struct MissionRow {
    pub name: String,
    /// True for the `[[mission]]` list.
    pub primary: bool,
    /// Takeoff mass (kg); `None` when the weight closure diverges for this mission.
    pub w0: Option<f64>,
    pub fuel: Option<f64>,
    pub payload: f64,
    pub empty: Option<f64>,
    /// Fuel fraction including reserves.
    pub fuel_fraction: Option<f64>,
    /// `w0` over the envelope `w0`; 1 for the driving mission.
    pub w0_ratio: Option<f64>,
    /// True for the mission that sets the aircraft takeoff weight.
    pub drives: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct MultiMissionReport {
    pub rows: Vec<MissionRow>,
    /// Name of the mission that sets the design.
    pub driver: String,
    /// Envelope takeoff mass (kg), the maximum over the missions.
    pub w0: f64,
    /// Wing area at the envelope weight (m2): `w0 g / (W/S)`.
    pub wing_area: f64,
    /// Sea-level static thrust (N) or power (W) at the envelope weight.
    pub installed: f64,
    /// Envelope weight over the primary-mission weight.
    pub growth_over_primary: f64,
}

/// Size every mission at the design point `(ws, loading)` and take the heaviest.
#[allow(clippy::too_many_arguments)]
pub fn analyse(
    primary: &[Segment],
    alts: &[AltMission],
    masses: &Masses,
    model: &WeightModel,
    layout: &ResolvedLayout,
    aero: &Aero,
    ws: f64,
    loading: f64,
) -> Option<MultiMissionReport> {
    if alts.is_empty() {
        return None;
    }
    let one = |name: &str, primary_row: bool, segs: &[Segment], payload: f64, res: f64| {
        let m = Masses {
            payload: Qty(payload),
            fuel_reserve_factor: res,
            ..masses.clone()
        };
        let s = size_with(&m, model, layout, segs, aero, ws, loading);
        MissionRow {
            name: name.to_string(),
            primary: primary_row,
            w0: s.as_ref().map(|s| s.w0),
            fuel: s.as_ref().map(|s| s.fuel),
            payload,
            empty: s.as_ref().map(|s| s.empty),
            fuel_fraction: s.as_ref().map(|s| s.mission.fuel_fraction),
            w0_ratio: None,
            drives: false,
        }
    };
    let mut rows = vec![one(
        "Primary mission",
        true,
        primary,
        masses.payload.0,
        masses.fuel_reserve_factor,
    )];
    for a in alts {
        rows.push(one(
            &a.name,
            false,
            &a.segments,
            a.payload.unwrap_or(masses.payload).0,
            a.fuel_reserve_factor.unwrap_or(masses.fuel_reserve_factor),
        ));
    }
    let (di, w0) = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.w0.map(|w| (i, w)))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    for (i, r) in rows.iter_mut().enumerate() {
        r.drives = i == di;
        r.w0_ratio = r.w0.map(|w| w / w0);
    }
    let primary_w0 = rows[0].w0.unwrap_or(w0);
    let w_n = w0 * G0;
    Some(MultiMissionReport {
        driver: rows[di].name.clone(),
        rows,
        w0,
        wing_area: w_n / ws,
        installed: loading * w_n,
        growth_over_primary: w0 / primary_w0,
    })
}

impl MultiMissionReport {
    /// Summary lines for the CLI.
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![format!(
            "{:<28} {:>9} {:>9} {:>9} {:>8}  {}",
            "mission", "W0 (kg)", "fuel (kg)", "payload", "W0 %", "status"
        )];
        for r in &self.rows {
            let f = |x: Option<f64>, d: usize| x.map_or("n/a".to_string(), |x| format!("{x:.d$}"));
            v.push(format!(
                "{:<28} {:>9} {:>9} {:>9.0} {:>8}  {}",
                r.name,
                f(r.w0, 0),
                f(r.fuel, 0),
                r.payload,
                r.w0_ratio
                    .map_or("n/a".into(), |x| format!("{:.1}", 100.0 * x)),
                if r.drives {
                    "DRIVES the design".to_string()
                } else if r.w0.is_none() {
                    "no closure".to_string()
                } else {
                    format!("slack {:.0} kg", self.w0 - r.w0.unwrap_or(self.w0))
                }
            ));
        }
        v.push(format!(
            "envelope: W0 {:.0} kg ({:+.1} % over the primary mission), wing area {:.2} m2, installed {:.0} (N or W)",
            self.w0,
            100.0 * (self.growth_over_primary - 1.0),
            self.wing_area,
            self.installed
        ));
        v
    }

    /// Per-mission table as CSV.
    pub fn csv(&self) -> String {
        let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
        let f = |x: Option<f64>, d: usize| x.map_or(String::new(), |x| format!("{x:.d$}"));
        let mut s = String::from(
            "mission,primary,w0_kg,fuel_kg,payload_kg,empty_kg,fuel_fraction,w0_over_envelope,drives_design\n",
        );
        for r in &self.rows {
            s += &format!(
                "{},{},{},{},{:.2},{},{},{},{}\n",
                q(&r.name),
                r.primary,
                f(r.w0, 2),
                f(r.fuel, 2),
                r.payload,
                f(r.empty, 2),
                f(r.fuel_fraction, 4),
                f(r.w0_ratio, 4),
                r.drives
            );
        }
        s += &format!(
            "\"envelope\",,{:.2},,,,,,\n\"envelope wing area m2\",,{:.3},,,,,,\n",
            self.w0, self.wing_area
        );
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use crate::solve::solve;

    fn project() -> Project {
        let t = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/multimission_trainer.toml"
        ))
        .unwrap();
        Project::from_toml(&t).unwrap()
    }

    #[test]
    fn heaviest_mission_drives_and_primary_matches_single_solve() {
        let p = project();
        let s = solve(&p);
        let m = s.multimission.expect("multimission");
        let d = s.design.unwrap();
        assert_eq!(m.driver, "Light strike");
        assert_eq!(m.rows.iter().filter(|r| r.drives).count(), 1);
        // The primary row is the ordinary single-mission closure at the same design point.
        assert!((m.rows[0].w0.unwrap() - d.sized.w0).abs() < 1e-9);
        assert!(m.w0 >= m.rows.iter().filter_map(|r| r.w0).fold(0.0, f64::max) - 1e-9);
        assert!((m.wing_area * d.ws / G0 - m.w0).abs() < 1e-6);
    }

    #[test]
    fn no_alt_missions_means_no_report_and_bad_input_is_rejected() {
        let mut p = project();
        p.alt_mission.clear();
        assert!(solve(&p).multimission.is_none());
        let mut a = project().alt_mission;
        a[1].name = a[0].name.clone();
        assert!(check(&a).is_err());
        a[1].name = "x".into();
        a[1].segments.clear();
        assert!(check(&a).is_err());
    }
}
