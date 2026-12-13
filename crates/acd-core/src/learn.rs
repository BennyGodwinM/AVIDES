//! Learning layer: worked textbook examples bundled with the program.
//!
//! Each example is a pair of embedded files in `data/learning/`: an entry (`<id>.toml`: book,
//! chapter, pages, given inputs, published answer, what to look at, and the checks) and the project
//! file it opens (`<id>.project.toml`). A check compares a number the solver produces with the
//! value printed in the book; it is computed live, never stored.

use crate::constraints::{Constraint, ConstraintKind, Limit};
use crate::methods;
use crate::mission::{fuel_fraction, Segment};
use crate::project::Project;
use crate::propulsion::Propulsion;
use serde::Deserialize;

/// 1 lbf/ft2 in N/m2.
const PSF: f64 = 4.4482216152605 / 0.09290304;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    /// Required thrust (or power) loading of a constraint at `ws_psf`.
    RequiredLoading,
    /// Wing-loading limit (lbf/ft2) of a stall or landing constraint.
    MaxWingLoading,
    /// Wing loading (lbf/ft2) at which the constraint's required thrust loading is smallest
    /// (found by scanning W/S from 5 to 300 lbf/ft2 in steps of 0.05).
    BestWingLoading,
    /// End weight fraction of the project's mission (all segments, or only the one named by
    /// `segment`, flown alone at beta = 1) at `ws_psf`.
    MissionFraction,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Check {
    pub label: String,
    pub kind: CheckKind,
    #[serde(default)]
    pub constraint: String,
    #[serde(default)]
    pub ws_psf: f64,
    /// Compare the installed thrust loading (required loading times the propulsion lapse at the
    /// constraint's altitude and Mach) instead of the sea-level static one.
    #[serde(default)]
    pub installed: bool,
    /// Mission segment name for `mission_fraction` (default: the whole mission).
    #[serde(default)]
    pub segment: Option<String>,
    pub book: f64,
    /// Relative tolerance (0.01 = 1 %), set by how many digits the book prints.
    pub tol: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Example {
    pub id: String,
    pub title: String,
    pub source: String,
    pub chapter: String,
    pub pages: String,
    pub given: Vec<String>,
    pub published: String,
    pub look_at: String,
    /// File name of the embedded project.
    pub project: String,
    #[serde(default, rename = "check")]
    pub checks: Vec<Check>,
}

/// One check evaluated against the solver.
#[derive(Clone, Debug)]
pub struct CheckResult {
    pub label: String,
    pub ours: f64,
    pub book: f64,
    pub rel_err: f64,
    pub tol: f64,
    pub pass: bool,
}

const ENTRIES: &[(&str, &str, &str)] = &[
    (
        include_str!("../../../data/learning/mattingly-aaf-supercruise.toml"),
        "mattingly-aaf-supercruise.project.toml",
        include_str!("../../../data/learning/mattingly-aaf-supercruise.project.toml"),
    ),
    (
        include_str!("../../../data/learning/mattingly-aaf-turn-09.toml"),
        "mattingly-aaf-turn-09.project.toml",
        include_str!("../../../data/learning/mattingly-aaf-turn-09.project.toml"),
    ),
    (
        include_str!("../../../data/learning/mattingly-aaf-turn-16.toml"),
        "mattingly-aaf-turn-16.project.toml",
        include_str!("../../../data/learning/mattingly-aaf-turn-16.project.toml"),
    ),
    (
        include_str!("../../../data/learning/sadraey-4-4-stall.toml"),
        "sadraey-4-4-stall.project.toml",
        include_str!("../../../data/learning/sadraey-4-4-stall.project.toml"),
    ),
    (
        include_str!("../../../data/learning/nicolai-5-1-cruise-fraction.toml"),
        "nicolai-5-1-cruise-fraction.project.toml",
        include_str!("../../../data/learning/nicolai-5-1-cruise-fraction.project.toml"),
    ),
    (
        include_str!("../../../data/learning/nicolai-6-5-best-ws-accel.toml"),
        "nicolai-6-5-best-ws-accel.project.toml",
        include_str!("../../../data/learning/nicolai-6-5-best-ws-accel.project.toml"),
    ),
    (
        include_str!("../../../data/learning/nicolai-6-6-best-ws-combat.toml"),
        "nicolai-6-6-best-ws-combat.project.toml",
        include_str!("../../../data/learning/nicolai-6-6-best-ws-combat.project.toml"),
    ),
    (
        include_str!("../../../data/learning/raymer-asw-box-3-1.toml"),
        "raymer-asw-box-3-1.project.toml",
        include_str!("../../../data/learning/raymer-asw-box-3-1.project.toml"),
    ),
    (
        include_str!("../../../data/learning/roskam-3-1-1-stall.toml"),
        "roskam-3-1-1-stall.project.toml",
        include_str!("../../../data/learning/roskam-3-1-1-stall.project.toml"),
    ),
    (
        include_str!("../../../data/learning/roskam-3-3-6-navy-landing.toml"),
        "roskam-3-3-6-navy-landing.project.toml",
        include_str!("../../../data/learning/roskam-3-3-6-navy-landing.project.toml"),
    ),
    (
        include_str!("../../../data/learning/roskam-3-6-5-jet-vmax.toml"),
        "roskam-3-6-5-jet-vmax.project.toml",
        include_str!("../../../data/learning/roskam-3-6-5-jet-vmax.project.toml"),
    ),
    (
        include_str!("../../../data/learning/roskam-3-7-2-far23-landing.toml"),
        "roskam-3-7-2-far23-landing.project.toml",
        include_str!("../../../data/learning/roskam-3-7-2-far23-landing.project.toml"),
    ),
];

/// All bundled examples, in display order.
pub fn examples() -> Vec<Example> {
    ENTRIES
        .iter()
        .map(|(entry, _, _)| toml::from_str(entry).expect("bundled learning entry is valid"))
        .collect()
}

pub fn find(id: &str) -> Option<Example> {
    examples().into_iter().find(|e| e.id == id)
}

impl Example {
    /// The project file text this example opens.
    pub fn project_text(&self) -> &'static str {
        ENTRIES
            .iter()
            .find(|(_, name, _)| *name == self.project)
            .map(|(_, _, t)| *t)
            .expect("example project is bundled")
    }

    pub fn load_project(&self) -> Result<Project, String> {
        Project::from_toml(self.project_text()).map_err(|e| e.to_string())
    }

    /// Run every check against the solver.
    pub fn compare(&self) -> Result<Vec<CheckResult>, String> {
        let p = self.load_project()?;
        let r = p.resolve();
        self.checks
            .iter()
            .map(|c| {
                if let CheckKind::MissionFraction = c.kind {
                    let segs: Vec<Segment> = p
                        .mission
                        .iter()
                        .filter(|s| c.segment.as_deref().is_none_or(|n| segment_name(s) == n))
                        .cloned()
                        .collect();
                    if segs.is_empty() {
                        return Err(format!("{}: no such mission segment", c.label));
                    }
                    let ours = fuel_fraction(&segs, &r.aero, c.ws_psf * PSF, 1.0).end_fraction;
                    return Ok(result(c, ours));
                }
                let con = r
                    .constraints
                    .iter()
                    .find(|k| k.name == c.constraint)
                    .ok_or_else(|| format!("constraint '{}' not in project", c.constraint))?;
                let eval = |ws: f64| methods::evaluate(p.method, con, &r.aero, &p.propulsion, ws);
                let ours = match (&c.kind, eval(c.ws_psf * PSF)) {
                    (CheckKind::BestWingLoading, _) => {
                        let (mut best, mut at) = (f64::INFINITY, 0.0);
                        for i in 0..5900 {
                            let ws = 5.0 + 0.05 * i as f64;
                            if let Limit::Loading(t) = eval(ws * PSF) {
                                if t < best {
                                    best = t;
                                    at = ws;
                                }
                            }
                        }
                        at
                    }
                    (CheckKind::RequiredLoading, Limit::Loading(t)) => {
                        if c.installed {
                            t * installed_lapse(con, &p.propulsion)
                        } else {
                            t
                        }
                    }
                    (CheckKind::MaxWingLoading, Limit::MaxWingLoading(w)) => w / PSF,
                    (_, other) => return Err(format!("{}: unexpected limit {other:?}", c.label)),
                };
                Ok(result(c, ours))
            })
            .collect()
    }
}

fn segment_name(s: &Segment) -> &str {
    match s {
        Segment::Fixed { name, .. }
        | Segment::Cruise { name, .. }
        | Segment::Loiter { name, .. }
        | Segment::Climb { name, .. }
        | Segment::Combat { name, .. }
        | Segment::Hover { name, .. } => name,
    }
}

/// Propulsion lapse at a cruise constraint's altitude and Mach (1 for other kinds).
fn installed_lapse(c: &Constraint, p: &Propulsion) -> f64 {
    match &c.kind {
        ConstraintKind::Cruise {
            altitude,
            mach: Some(m),
            ..
        } => p.alpha(altitude.0, *m),
        _ => 1.0,
    }
}

fn result(c: &Check, ours: f64) -> CheckResult {
    let rel_err = (ours - c.book).abs() / c.book.abs();
    CheckResult {
        label: c.label.clone(),
        ours,
        book: c.book,
        rel_err,
        tol: c.tol,
        pass: rel_err <= c.tol,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_loads_solves_and_matches_its_book_within_tolerance() {
        let all = examples();
        assert!(all.len() >= 12);
        for e in &all {
            assert!(!e.checks.is_empty(), "{} has no checks", e.id);
            let p = e.load_project().unwrap();
            assert!(
                crate::solve::solve(&p).design.is_some(),
                "{} infeasible",
                e.id
            );
            for r in e.compare().unwrap() {
                assert!(
                    r.pass,
                    "{} / {}: ours {:.4} book {:.4} err {:.2}% > {:.2}%",
                    e.id,
                    r.label,
                    r.ours,
                    r.book,
                    r.rel_err * 100.0,
                    r.tol * 100.0
                );
            }
        }
    }

    #[test]
    fn ids_are_unique_and_match_file_names() {
        let all = examples();
        for (i, e) in all.iter().enumerate() {
            assert_eq!(e.project, format!("{}.project.toml", e.id));
            assert!(all[i + 1..].iter().all(|o| o.id != e.id));
        }
    }
}
