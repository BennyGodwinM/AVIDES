//! Rotorcraft requirement sets (FAR/CS 27 and 29, ADS-33E / military hover and OEI, powered-lift SC-VTOL) applied to
//! a [`VtolProject`]. Data lives in `data/rotorcraft/requirement_sets.toml`; every class carries a `source` and a
//! `basis` of `verified` (read from the primary text) or `placeholder`.

use crate::rotorcraft::VtolProject;
use serde::Deserialize;

const FT: f64 = 0.3048;
const FPM: f64 = 0.3048 / 60.0;
const DATA: &str = include_str!("../../../data/rotorcraft/requirement_sets.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct RotorClass {
    pub id: String,
    pub description: String,
    pub hover_altitude_ft: Option<f64>,
    pub hover_delta_isa_k: Option<f64>,
    pub vertical_climb_fpm: Option<f64>,
    pub engines: Option<u32>,
    pub oei_hover_fraction: Option<f64>,
    pub oei_rating: Option<f64>,
    pub hover_margin: Option<f64>,
    /// "verified" or "placeholder".
    pub basis: String,
    pub source: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RotorSet {
    pub id: String,
    pub title: String,
    pub source: String,
    #[serde(rename = "class")]
    pub classes: Vec<RotorClass>,
}

#[derive(Deserialize)]
struct File {
    #[allow(dead_code)]
    schema: u32,
    set: Vec<RotorSet>,
}

#[derive(Debug, thiserror::Error)]
pub enum RotorReqError {
    #[error("bundled rotorcraft requirement data is invalid: {0}")]
    Data(String),
    #[error("unknown requirement set '{0}' (available: {1})")]
    NoSet(String, String),
    #[error("set '{0}' has no class '{1}' (available: {2})")]
    NoClass(String, String, String),
}

/// All bundled sets.
pub fn sets() -> Result<Vec<RotorSet>, RotorReqError> {
    toml::from_str::<File>(DATA)
        .map(|f| f.set)
        .map_err(|e| RotorReqError::Data(e.to_string()))
}

/// Whether `spec` (`set:class`) was read from its primary text, and its source. `None` when the
/// set or class is not in the bundled data.
pub fn basis_of(spec: &str) -> Option<(bool, String)> {
    let (sid, cid) = spec.split_once(':')?;
    let set = sets().ok()?.into_iter().find(|s| s.id == sid)?;
    let class = set.classes.into_iter().find(|c| c.id == cid)?;
    Some((class.basis == "verified", class.source))
}

/// The one line shown with any result sized to a requirement set.
pub fn basis_line(spec: &str) -> String {
    match basis_of(spec) {
        Some((true, source)) => format!("Requirements {spec}: read from the source. {source}"),
        Some((false, source)) => format!(
            "Requirements {spec}: UNVERIFIED placeholder values, not a compliance check. {source}"
        ),
        None => format!("Requirements {spec}: UNVERIFIED, not in this version's data."),
    }
}

/// What [`apply_set`] changed.
#[derive(Clone, Debug)]
pub struct AppliedRotor {
    pub set: String,
    pub class: String,
    pub changes: Vec<String>,
    pub placeholder: bool,
    pub source: String,
}

/// Apply `spec` (`set` or `set:class`; the first class when omitted) to the project's `requirements`.
pub fn apply_set(p: &mut VtolProject, spec: &str) -> Result<AppliedRotor, RotorReqError> {
    let all = sets()?;
    let (sid, cid) = match spec.split_once(':') {
        Some((a, b)) => (a, Some(b)),
        None => (spec, None),
    };
    let set = all.iter().find(|s| s.id == sid).ok_or_else(|| {
        RotorReqError::NoSet(
            sid.into(),
            all.iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        )
    })?;
    let ids = || {
        set.classes
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let class = match cid {
        Some(c) => set
            .classes
            .iter()
            .find(|k| k.id == c)
            .ok_or_else(|| RotorReqError::NoClass(sid.into(), c.into(), ids()))?,
        None => set
            .classes
            .first()
            .ok_or_else(|| RotorReqError::NoClass(sid.into(), String::new(), ids()))?,
    };
    let q = &mut p.requirements;
    let mut ch = Vec::new();
    if let Some(v) = class.hover_altitude_ft {
        q.hover_altitude = v * FT;
        ch.push(format!("hover altitude {v:.0} ft"));
    }
    if let Some(v) = class.hover_delta_isa_k {
        q.hover_delta_isa = v;
        ch.push(format!("hover ISA offset {v:+.0} K"));
    }
    if let Some(v) = class.vertical_climb_fpm {
        q.vertical_climb_rate = v * FPM;
        ch.push(format!("vertical climb {v:.0} ft/min"));
    }
    if let Some(v) = class.engines {
        q.engines = v;
        ch.push(format!("engines {v}"));
    }
    if let Some(v) = class.oei_hover_fraction {
        q.oei_hover_fraction = v;
        ch.push(format!("OEI hover fraction {v:.2}"));
    }
    if let Some(v) = class.oei_rating {
        q.oei_rating = v;
        ch.push(format!("OEI rating {v:.2}"));
    }
    if let Some(v) = class.hover_margin {
        q.hover_margin = v;
        ch.push(format!("hover margin {v:.2}"));
    }
    q.set = Some(format!("{}:{}", set.id, class.id));
    Ok(AppliedRotor {
        set: set.id.clone(),
        class: class.id.clone(),
        changes: ch,
        placeholder: class.basis != "verified",
        source: class.source.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> VtolProject {
        VtolProject::from_toml(include_str!("../../../examples-vtol/helicopter.toml")).unwrap()
    }

    #[test]
    fn data_parses_and_every_class_cites_a_source() {
        for s in sets().unwrap() {
            assert!(!s.source.is_empty());
            for c in &s.classes {
                assert!(!c.source.is_empty(), "{}:{}", s.id, c.id);
                assert!(c.basis == "verified" || c.basis == "placeholder");
            }
        }
    }

    #[test]
    fn far27_turbine_hover_ceiling() {
        // 14 CFR 27.49(a)(2)(ii): 2,500 ft, ISA+22 C
        let mut p = project();
        let a = apply_set(&mut p, "far27:turbine-helicopter").unwrap();
        assert!(!a.placeholder);
        assert!((p.requirements.hover_altitude - 2500.0 * 0.3048).abs() < 1e-9);
        assert_eq!(p.requirements.hover_delta_isa, 22.0);
    }

    #[test]
    fn far27_piston_hover_ceiling() {
        // 27.49(a)(2)(i): 4,000 ft standard atmosphere
        let mut p = project();
        apply_set(&mut p, "far27:piston-helicopter").unwrap();
        assert!((p.requirements.hover_altitude - 4000.0 * 0.3048).abs() < 1e-9);
        assert_eq!(p.requirements.hover_delta_isa, 0.0);
    }

    #[test]
    fn far29_category_a_needs_two_engines_and_oei() {
        // 29.67(a): OEI climb 100 ft/min at 200 ft, 150 ft/min at 1000 ft
        let mut p = project();
        let a = apply_set(&mut p, "far29:category-a").unwrap();
        assert!(!a.placeholder);
        assert_eq!(p.requirements.engines, 2);
        assert_eq!(p.requirements.oei_hover_fraction, 1.0);
        let mut b = project();
        apply_set(&mut b, "far29:category-b").unwrap();
        assert_eq!(b.requirements.oei_hover_fraction, 0.0);
    }

    #[test]
    fn military_is_flagged_placeholder() {
        let mut p = project();
        let a = apply_set(&mut p, "ads33").unwrap();
        assert!(a.placeholder);
        assert!((p.requirements.vertical_climb_rate - 500.0 * 0.3048 / 60.0).abs() < 1e-9);
        assert!(p.validate().is_ok());
    }

    #[test]
    fn sc_vtol_has_no_numeric_source_so_stays_placeholder() {
        // SC-VTOL-01 Issue 1 gives no numeric OEI or margin values
        for id in ["sc-vtol:enhanced", "sc-vtol:basic"] {
            let mut p = project();
            assert!(apply_set(&mut p, id).unwrap().placeholder, "{id}");
        }
        let mut p = project();
        apply_set(&mut p, "sc-vtol:enhanced").unwrap();
        assert_eq!(p.requirements.oei_hover_fraction, 1.0);
    }

    #[test]
    fn applying_a_set_is_remembered_with_its_basis() {
        let mut p = project();
        apply_set(&mut p, "sc-vtol").unwrap();
        let spec = p.requirements.set.clone().unwrap();
        assert!(spec.starts_with("sc-vtol:"));
        assert!(basis_line(&spec).contains("UNVERIFIED"));
        assert!(!basis_line("far27:turbine-helicopter").contains("UNVERIFIED"));
        assert!(basis_line("gone:class").contains("UNVERIFIED"));
        let back = VtolProject::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.requirements.set.as_deref(), Some(spec.as_str()));
    }

    #[test]
    fn unknown_set_and_class_are_errors() {
        let mut p = project();
        assert!(matches!(
            apply_set(&mut p, "nope"),
            Err(RotorReqError::NoSet(..))
        ));
        assert!(matches!(
            apply_set(&mut p, "far29:nope"),
            Err(RotorReqError::NoClass(..))
        ));
    }
}
