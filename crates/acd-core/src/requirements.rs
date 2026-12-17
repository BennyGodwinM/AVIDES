//! Apply the MIL-STD-3013 requirement definitions (crate `acd-requirements`) to a project.
//!
//! The project keeps its own magnitudes (distances, altitudes, Mach numbers). For each case the
//! class's requirement set covers (takeoff, landing, ceilings, maximum speed, sustained turn) the
//! matching constraint is replaced by the specification's definition: 50 ft obstacle, 1.10 Vs
//! liftoff, braking friction, rate of climb at the ceilings, Ps margin at maximum speed.
//! Constraints with no counterpart in the class are left alone.

use crate::atmosphere::isa;
use crate::constraints::{Constraint, ConstraintKind};
use crate::project::Project;
use acd_requirements::Library;
pub use acd_requirements::{Point, Program};

const FT: f64 = 0.3048;

#[derive(Debug, thiserror::Error)]
pub enum RequirementsError {
    #[error("requirements library: {0}")]
    Library(String),
    #[error("class '{0}' has no MIL-STD-3013 requirement set")]
    NoClass(String),
}

/// What [`apply_mil3013`] did.
#[derive(Debug, Clone, Default)]
pub struct Applied {
    pub replaced: Vec<String>,
    pub added: Vec<String>,
    /// Set when the project has no feasible design after the replacement: what to relax.
    pub warning: Option<String>,
}

fn solvable(p: &Project) -> bool {
    crate::solve::solve(p).design.is_some()
}

/// The obstacle takeoff case and the first distance (old, new, in metres) at which the project solves.
fn workable_takeoff(p: &Project) -> Option<(usize, f64, f64)> {
    let i = p.constraints.iter().position(|c| {
        matches!(
            c.kind,
            ConstraintKind::TakeoffRoll {
                obstacle_height: Some(_),
                ..
            }
        )
    })?;
    let ConstraintKind::TakeoffRoll { distance, .. } = p.constraints[i].kind else {
        return None;
    };
    let mut q = p.clone();
    for k in 1..=40 {
        let f = 1.0 + 0.1 * k as f64;
        if let ConstraintKind::TakeoffRoll { distance: d, .. } = &mut q.constraints[i].kind {
            d.0 = distance.0 * f;
        }
        if solvable(&q) {
            return Some((i, distance.0, distance.0 * f));
        }
    }
    None
}

/// Why a project that was solvable before is not after: look for the takeoff distance that works.
fn diagnose(p: &Project) -> String {
    if let Some((_, old, new)) = workable_takeoff(p) {
        return format!(
            "No feasible design with the specification's takeoff definition (total distance over a 50 ft obstacle) at {:.0} ft; it first solves at about {:.0} ft. Relax the distance or the other requirements.",
            old / FT,
            new / FT
        );
    }
    "No feasible design point after applying the specification's definitions; relax a requirement or widen the sweep.".to_string()
}

/// Lengthen the obstacle takeoff distance to the first value (rounded up to 50 ft) at which the
/// project solves. Returns the old and new distance in feet, or `None` when it already solves or no
/// distance up to five times the original helps. Used when creating a project from a class preset,
/// whose generic takeoff distance predates the specification's obstacle definition.
pub fn relax_takeoff_to_feasible(p: &mut Project) -> Option<(f64, f64)> {
    if solvable(p) {
        return None;
    }
    let (i, old, new) = workable_takeoff(p)?;
    let rounded = (new / FT / 50.0).ceil() * 50.0 * FT;
    if let ConstraintKind::TakeoffRoll { distance, .. } = &mut p.constraints[i].kind {
        distance.0 = rounded;
    }
    if !solvable(p) {
        if let ConstraintKind::TakeoffRoll { distance, .. } = &mut p.constraints[i].kind {
            distance.0 = new;
        }
    }
    let now = match p.constraints[i].kind {
        ConstraintKind::TakeoffRoll { distance, .. } => distance.0,
        _ => new,
    };
    let c = &mut p.constraints[i];
    c.name = c.name.replace(
        &format!("{:.0} ft", old / FT),
        &format!("{:.0} ft", now / FT),
    );
    Some((old / FT, now / FT))
}

fn point(alt: f64, mach: Option<f64>, speed: Option<f64>) -> Option<Point> {
    let a = isa(alt).sound_speed;
    let m = mach.or_else(|| speed.map(|v| v / a))?;
    Some(Point {
        altitude_ft: alt / FT,
        mach: m,
    })
}

/// Classes that have a MIL-STD-3013 requirement set.
pub fn available_classes() -> Vec<String> {
    Library::bundled()
        .map(|l| l.classes.iter().map(|c| c.id.clone()).collect())
        .unwrap_or_default()
}

/// Replace the project's matching cases by the MIL-STD-3013 definitions for `class`.
pub fn apply_mil3013(p: &mut Project, class: &str) -> Result<Applied, RequirementsError> {
    let lib = Library::bundled().map_err(|e| RequirementsError::Library(e.to_string()))?;
    if lib.class(class).is_none() {
        return Err(RequirementsError::NoClass(class.to_string()));
    }
    let mut prog = Program::default();
    // (index of source constraint, name prefix of the emitted case)
    let mut sources: Vec<(usize, &str)> = Vec::new();
    let mut best_ceiling: Option<(usize, f64)> = None;
    let mut best_speed: Option<(usize, f64)> = None;
    for (i, c) in p.constraints.iter().enumerate().filter(|(_, c)| c.enabled) {
        match &c.kind {
            ConstraintKind::TakeoffRoll {
                altitude, distance, ..
            } if prog.takeoff_distance_ft.is_none() => {
                prog.takeoff_distance_ft = Some(distance.0 / FT);
                prog.field_elevation_ft = altitude.0 / FT;
                sources.push((i, "Takeoff"));
            }
            ConstraintKind::LandingRoll { distance, .. } if prog.landing_roll_ft.is_none() => {
                prog.landing_roll_ft = Some(distance.0 / FT);
                prog.landing_beta = Some(c.beta);
                sources.push((i, "Landing roll"));
            }
            ConstraintKind::Climb { altitude, rate, .. } => {
                // The ceiling case is the highest climb requirement with a small rate (<= 2.5 m/s).
                if rate.0 <= 2.5 && best_ceiling.is_none_or(|(_, h)| altitude.0 > h) {
                    best_ceiling = Some((i, altitude.0));
                }
            }
            ConstraintKind::Cruise {
                mach,
                speed,
                altitude,
            } => {
                let m = mach
                    .or_else(|| speed.map(|v| v.0 / isa(altitude.0).sound_speed))
                    .unwrap_or(0.0);
                if best_speed.is_none_or(|(_, bm)| m > bm) {
                    best_speed = Some((i, m));
                }
            }
            ConstraintKind::Turn {
                altitude,
                mach,
                speed,
                n,
            } if prog.sustained_turn.is_none() => {
                if let Some(pt) = point(altitude.0, *mach, speed.map(|v| v.0)) {
                    prog.sustained_turn = Some((pt, *n));
                    sources.push((i, "Sustained"));
                }
            }
            _ => {}
        }
    }
    if let Some((i, _)) = best_ceiling {
        if let ConstraintKind::Climb {
            altitude,
            mach,
            speed,
            ..
        } = &p.constraints[i].kind
        {
            prog.service_ceiling = point(altitude.0, *mach, speed.map(|v| v.0));
            sources.push((i, "Service ceiling"));
        }
    }
    if let Some((i, _)) = best_speed {
        if let ConstraintKind::Cruise {
            altitude,
            mach,
            speed,
        } = &p.constraints[i].kind
        {
            prog.max_speed = point(altitude.0, *mach, speed.map(|v| v.0));
            sources.push((i, "Maximum speed"));
        }
    }
    let text = lib
        .constraints_for(class, &prog)
        .map_err(|e| RequirementsError::Library(e.to_string()))?;
    #[derive(serde::Deserialize)]
    struct Wrap {
        #[serde(default)]
        constraints: Vec<Constraint>,
    }
    let emitted: Wrap =
        toml::from_str(&text).map_err(|e| RequirementsError::Library(e.to_string()))?;
    let mut out = Applied::default();
    let mut remove = Vec::new();
    let mut new_c = Vec::new();
    for mut e in emitted.constraints {
        if let Some(&(i, _)) = sources.iter().find(|(_, pre)| e.name.starts_with(pre)) {
            let old = &p.constraints[i];
            if !matches!(e.kind, ConstraintKind::LandingRoll { .. }) {
                e.beta = old.beta;
            }
            e.cdr = old.cdr;
            if !remove.contains(&i) {
                remove.push(i);
                out.replaced.push(old.name.clone());
            }
        }
        out.added.push(e.name.clone());
        new_c.push(e);
    }
    remove.sort_unstable_by(|a, b| b.cmp(a));
    for i in remove {
        p.constraints.remove(i);
    }
    p.constraints.extend(new_c);
    p.validate()
        .map_err(|e| RequirementsError::Library(e.to_string()))?;
    if !solvable(p) {
        out.warning = Some(diagnose(p));
    }
    Ok(out)
}

/// Add the cases the class's MIL-STD-3013 requirements define from the program's own magnitudes
/// (`prog`), whether or not the project has matching cases. Same-named cases are replaced; others stay.
pub fn apply_program(
    p: &mut Project,
    class: &str,
    prog: &Program,
) -> Result<Applied, RequirementsError> {
    let lib = Library::bundled().map_err(|e| RequirementsError::Library(e.to_string()))?;
    if lib.class(class).is_none() {
        return Err(RequirementsError::NoClass(class.to_string()));
    }
    let text = lib
        .constraints_for(class, prog)
        .map_err(|e| RequirementsError::Library(e.to_string()))?;
    #[derive(serde::Deserialize)]
    struct Wrap {
        #[serde(default)]
        constraints: Vec<Constraint>,
    }
    let emitted: Wrap =
        toml::from_str(&text).map_err(|e| RequirementsError::Library(e.to_string()))?;
    let mut out = Applied::default();
    for e in emitted.constraints {
        // A project has one takeoff and one landing requirement: the program's replaces them, so
        // the diagram does not show two takeoff curves. Other cases are replaced by name only.
        let same_kind = |c: &Constraint| {
            matches!(
                (&c.kind, &e.kind),
                (
                    ConstraintKind::TakeoffRoll { .. },
                    ConstraintKind::TakeoffRoll { .. }
                ) | (
                    ConstraintKind::LandingRoll { .. },
                    ConstraintKind::LandingRoll { .. }
                )
            ) && !c.name.contains("hot day")
                && !e.name.contains("hot day")
        };
        while let Some(i) = p
            .constraints
            .iter()
            .position(|c| c.name == e.name || same_kind(c))
        {
            out.replaced.push(p.constraints.remove(i).name);
        }
        out.added.push(e.name.clone());
        p.constraints.push(e);
    }
    p.validate()
        .map_err(|e| RequirementsError::Library(e.to_string()))?;
    if !solvable(p) {
        out.warning = Some(diagnose(p));
    }
    Ok(out)
}

/// Add the FAR 25 climb requirements for an airplane with `engines` engines (2 to 4): second segment,
/// en-route (clean, 1.25 Vs), approach climb (one engine out) and landing climb (all engines). Gradients
/// from Roskam, Airplane Design Part I, Sec. 3.4.6 (FAR 25.121, 25.119). Landing cases use 90 percent of
/// takeoff weight. Existing constraints are kept; same-named ones are replaced.
pub fn apply_far25(p: &mut Project, engines: u32) -> Result<Applied, RequirementsError> {
    use crate::constraints::StallConfig;
    use crate::units::Qty;
    if !(2..=4).contains(&engines) {
        return Err(RequirementsError::Library(format!(
            "FAR 25 gradients are defined for 2 to 4 engines, not {engines}"
        )));
    }
    let i = (engines - 2) as usize;
    let second = [0.024, 0.027, 0.030][i];
    let enroute = [0.012, 0.015, 0.017][i];
    let approach = [0.021, 0.024, 0.027][i];
    let mk =
        |name: &str, gradient: f64, k: f64, cfg: StallConfig, oei: bool, beta: f64| Constraint {
            name: name.to_string(),
            kind: ConstraintKind::ClimbGradient {
                altitude: Qty(0.0),
                gradient,
                speed_factor: k,
                configuration: cfg,
                stall_rate_coefficient: None,
            },
            beta,
            cdr: 0.0,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: if oei { Some(engines) } else { None },
        };
    let cases = vec![
        mk(
            &format!("FAR 25.121(b) second segment {:.1} % OEI", second * 100.0),
            second,
            1.2,
            StallConfig::Takeoff,
            true,
            1.0,
        ),
        mk(
            &format!("FAR 25.121(c) en-route {:.1} % OEI", enroute * 100.0),
            enroute,
            1.25,
            StallConfig::Clean,
            true,
            1.0,
        ),
        mk(
            &format!("FAR 25.121(d) approach climb {:.1} % OEI", approach * 100.0),
            approach,
            1.5,
            StallConfig::Landing,
            true,
            0.9,
        ),
        {
            let mut c = mk(
                "FAR 25.119 landing climb 3.2 % AEO",
                0.032,
                1.3,
                StallConfig::Landing,
                false,
                0.9,
            );
            c.cdr = 0.02; // gear down (Raymer ch. 5)
            c
        },
    ];
    let mut out = Applied::default();
    for c in cases {
        if let Some(pos) = p.constraints.iter().position(|o| o.name == c.name) {
            p.constraints.remove(pos);
            out.replaced.push(c.name.clone());
        }
        out.added.push(c.name.clone());
        p.constraints.push(c);
    }
    p.validate()
        .map_err(|e| RequirementsError::Library(e.to_string()))?;
    if !solvable(p) {
        out.warning = Some("No feasible design point with the FAR 25 climb cases added; relax a requirement or widen the sweep.".into());
    }
    Ok(out)
}

/// Add the FAR 23 (legacy, pre-amendment 64) climb requirements: 23.65 all-engines climb gradient 1:12 with
/// takeoff flaps and gear up, 23.77 balked-landing gradient 1:30 with landing flaps and gear down. With
/// `turbine`, also the 4 percent gradient (23.65) and zero-gradient (23.77) cases at 5,000 ft and 81 F.
/// Source: Roskam, Airplane Design Part I, Sec. 3.4.3. Climb speed for 23.65 is taken as 1.2 Vs (the book
/// does not fix it); the balked landing is flown at 1.3 Vs. Engine-out rules (23.67) are rate-based and not added.
pub fn apply_far23(
    p: &mut Project,
    turbine: bool,
    twin: bool,
) -> Result<Applied, RequirementsError> {
    use crate::constraints::StallConfig;
    use crate::units::Qty;
    const FT5000: f64 = 5000.0 * 0.3048;
    // 81 F = 27.2 C against ISA 5,000 ft (5.1 C)
    let hot = (81.0 - 32.0) / 1.8 - (288.15 - 0.0065 * FT5000 - 273.15);
    let mk = |name: &str,
              altitude: f64,
              gradient: f64,
              k: f64,
              cfg: StallConfig,
              cdr: f64,
              delta_isa: f64| Constraint {
        name: name.to_string(),
        kind: ConstraintKind::ClimbGradient {
            altitude: Qty(altitude),
            gradient,
            speed_factor: k,
            configuration: cfg,
            stall_rate_coefficient: None,
        },
        beta: 1.0,
        cdr,
        delta_isa,
        enabled: true,
        thrust_factor: 1.0,
        engines_total: None,
    };
    let mut cases = vec![
        mk(
            "FAR 23.65 climb 1:12 (8.3 %) sea level",
            0.0,
            1.0 / 12.0,
            1.2,
            StallConfig::Takeoff,
            0.0,
            0.0,
        ),
        mk(
            "FAR 23.77 balked landing 1:30 (3.3 %)",
            0.0,
            1.0 / 30.0,
            1.3,
            StallConfig::Landing,
            0.02,
            0.0,
        ),
    ];
    if turbine {
        cases.push(mk(
            "FAR 23.65 turbine climb 4 % at 5000 ft, 81 F",
            FT5000,
            0.04,
            1.2,
            StallConfig::Takeoff,
            0.0,
            hot,
        ));
        cases.push(mk(
            "FAR 23.77 turbine zero gradient at 5000 ft, 81 F",
            FT5000,
            0.0,
            1.3,
            StallConfig::Landing,
            0.02,
            hot,
        ));
    }
    if twin && !turbine {
        // FAR 23.67(a)(1): twin of 6,000 lb or less with Vso above 61 kt, one engine out, 5,000 ft.
        // Roskam Part I Sec. 3.4.5 flies it clean at about 1.3 Vs with the stopped propeller adding 0.005 to CD0.
        let mut c = mk(
            "FAR 23.67 one engine out, 0.027 Vso^2 at 5000 ft",
            FT5000,
            0.0,
            1.3,
            StallConfig::Clean,
            0.005,
            0.0,
        );
        if let ConstraintKind::ClimbGradient {
            stall_rate_coefficient,
            ..
        } = &mut c.kind
        {
            *stall_rate_coefficient = Some(0.027);
        }
        c.engines_total = Some(2);
        cases.push(c);
    }
    let mut out = Applied::default();
    for c in cases {
        if let Some(pos) = p.constraints.iter().position(|o| o.name == c.name) {
            p.constraints.remove(pos);
            out.replaced.push(c.name.clone());
        }
        out.added.push(c.name.clone());
        p.constraints.push(c);
    }
    p.validate()
        .map_err(|e| RequirementsError::Library(e.to_string()))?;
    if !solvable(p) {
        out.warning = Some("No feasible design point with the FAR 23 climb cases added; relax a requirement or widen the sweep.".into());
    }
    Ok(out)
}

/// One constraint of a project with the requirement it traces to, for the reports.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceRow {
    pub constraint: String,
    /// Constraint type as written in the project file (`takeoff_roll`, `climb_gradient`, ...).
    pub kind: &'static str,
    /// Requirement or definition title from the library; empty when the name cites a regulation only.
    pub requirement: String,
    /// "MIL-STD-3013 3.2.8 (PDF p. 28)", "FAR 25.121", or "user-defined".
    pub source: String,
    /// `spec`, `derived`, `book`, `program`, `regulation` or `user`.
    pub basis: &'static str,
}

fn kind_tag(k: &ConstraintKind) -> &'static str {
    match k {
        ConstraintKind::Cruise { .. } => "cruise",
        ConstraintKind::Turn { .. } => "turn",
        ConstraintKind::Climb { .. } => "climb",
        ConstraintKind::SpecificExcessPower { .. } => "specific_excess_power",
        ConstraintKind::ClimbGradient { .. } => "climb_gradient",
        ConstraintKind::BalancedField { .. } => "balanced_field",
        ConstraintKind::TakeoffRoll { .. } => "takeoff_roll",
        ConstraintKind::LandingRoll { .. } => "landing_roll",
        ConstraintKind::Stall { .. } => "stall",
    }
}

/// The word after `marker` ("MIL-STD-3013 3.2.8" -> "3.2.8"), trailing punctuation removed.
fn cite_after<'a>(name: &'a str, marker: &str) -> Option<&'a str> {
    let i = name.find(marker)? + marker.len();
    let w = name[i..].split_whitespace().next()?;
    let w = w.trim_end_matches([')', ',', ';', '.']);
    (!w.is_empty()).then_some(w)
}

/// Trace every enabled constraint to its source. Constraints written by the requirement presets
/// carry their citation in the name ("(MIL-STD-3013 3.2.8)", "(FAR 25.121)"); the paragraph is
/// looked up in the bundled library for the requirement title, basis and PDF page.
pub fn trace(p: &Project) -> Vec<TraceRow> {
    let lib = Library::bundled().ok();
    let mut out = Vec::new();
    for c in p.constraints.iter().filter(|c| c.enabled) {
        let mut row = TraceRow {
            constraint: c.name.clone(),
            kind: kind_tag(&c.kind),
            requirement: String::new(),
            source: "user-defined".into(),
            basis: "user",
        };
        if let Some(para) = cite_after(&c.name, "MIL-STD-3013") {
            row.source = format!("MIL-STD-3013 {para}");
            row.basis = "spec";
            if let Some(lib) = &lib {
                let hit = lib
                    .classes
                    .iter()
                    .flat_map(|cl| cl.requirement.iter())
                    .find_map(|r| {
                        r.source
                            .iter()
                            .find(|s| s.doc == "mil-std-3013" && s.para == para)
                            .map(|s| (r.title.clone(), r.basis, s.pdf_page))
                    })
                    .or_else(|| {
                        lib.rules.iter().find_map(|r| {
                            r.source
                                .iter()
                                .find(|s| s.doc == "mil-std-3013" && s.para == para)
                                .map(|s| (r.title.clone(), r.basis, s.pdf_page))
                        })
                    });
                if let Some((title, basis, page)) = hit {
                    row.requirement = title;
                    row.basis = match basis {
                        acd_requirements::Basis::Spec => "spec",
                        acd_requirements::Basis::Textbook => "book",
                        acd_requirements::Basis::Derived => "derived",
                        acd_requirements::Basis::Typical => "program",
                    };
                    if page > 0 {
                        row.source = format!("MIL-STD-3013 {para} (PDF p. {page})");
                    }
                }
            }
        } else if c.name.contains("MIL-STD-3013") {
            row.source = "MIL-STD-3013 (definition of the case)".into();
            row.basis = "spec";
        } else if let Some(r) = cite_after(&c.name, "FAR") {
            row.source = format!("FAR {r}");
            row.basis = "regulation";
        } else if let Some(r) = cite_after(&c.name, "CS") {
            row.source = format!("CS {r}");
            row.basis = "regulation";
        }
        out.push(row);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_gets_spec_definitions_and_a_diagnosis_when_infeasible() {
        for id in available_classes() {
            let mut p = crate::library::instantiate_by_id(&id, &Default::default()).unwrap();
            let a = apply_mil3013(&mut p, &id).unwrap();
            assert!(!a.added.is_empty(), "{id}");
            assert!(
                p.constraints
                    .iter()
                    .any(|c| c.name.contains("MIL-STD-3013")),
                "{id}"
            );
            assert_eq!(a.warning.is_some(), !solvable(&p), "{id}");
        }
    }

    #[test]
    fn light_has_no_requirement_set() {
        let mut p = crate::library::instantiate_by_id("light", &Default::default()).unwrap();
        assert!(matches!(
            apply_mil3013(&mut p, "light"),
            Err(RequirementsError::NoClass(_))
        ));
    }

    #[test]
    fn obstacle_takeoff_at_1_10_vs_is_solvable() {
        // Regression: k = 1.1 used to make the transition load factor 0.8 * 1.1^2 < 1 (always impossible).
        let mut p = crate::library::instantiate_by_id("trainer", &Default::default()).unwrap();
        let a = apply_mil3013(&mut p, "trainer").unwrap();
        assert!(a.warning.is_none(), "{:?}", a.warning);
    }

    #[test]
    fn infeasible_fighter_names_the_distance_that_works() {
        let mut p = crate::library::instantiate_by_id("fighter", &Default::default()).unwrap();
        let a = apply_mil3013(&mut p, "fighter").unwrap();
        assert!(a
            .warning
            .as_deref()
            .is_some_and(|w| w.contains("first solves at about")));
    }

    #[test]
    fn far25_adds_four_cases_by_engine_count() {
        let mut p = crate::library::instantiate_by_id("transport", &Default::default()).unwrap();
        let n = p.constraints.len();
        let a = apply_far25(&mut p, 4).unwrap();
        assert_eq!(a.added.len(), 4);
        assert_eq!(p.constraints.len(), n + 4);
        assert!(p.constraints.iter().any(|c| c.name.contains("3.0 % OEI")));
        assert!(apply_far25(&mut p, 1).is_err());
        apply_far25(&mut p, 4).unwrap();
        assert_eq!(p.constraints.len(), n + 4);
    }

    #[test]
    fn far23_adds_two_cases_and_two_for_turbines() {
        let mut p = crate::library::instantiate_by_id("light", &Default::default()).unwrap();
        let n = p.constraints.len();
        assert_eq!(apply_far23(&mut p, false, false).unwrap().added.len(), 2);
        assert_eq!(apply_far23(&mut p, true, false).unwrap().added.len(), 4);
        assert_eq!(apply_far23(&mut p, false, true).unwrap().added.len(), 3);
        assert_eq!(p.constraints.len(), n + 5); // the first two were replaced, not duplicated; the twin case is new
        let hot = p
            .constraints
            .iter()
            .find(|c| c.name.contains("turbine climb"))
            .unwrap();
        assert!((hot.delta_isa - 22.1).abs() < 0.3, "{}", hot.delta_isa);
    }

    #[test]
    fn trace_finds_the_spec_paragraph_and_regulation_cites() {
        let mut p = crate::library::instantiate_by_id("transport", &Default::default()).unwrap();
        apply_mil3013(&mut p, "transport").unwrap();
        apply_far25(&mut p, 2).unwrap();
        let rows = trace(&p);
        let spec = rows
            .iter()
            .find(|r| r.source.starts_with("MIL-STD-3013"))
            .expect("a spec-cited row");
        assert_eq!(spec.basis, "spec");
        assert!(spec.source.contains("PDF p."), "{}", spec.source);
        assert!(!spec.requirement.is_empty());
        assert!(rows.iter().any(|r| r.source.starts_with("FAR 25.")));
    }

    #[test]
    fn relaxing_the_takeoff_makes_the_fighter_preset_solve() {
        let mut p = crate::library::instantiate_by_id("fighter", &Default::default()).unwrap();
        let a = apply_mil3013(&mut p, "fighter").unwrap();
        assert!(a.warning.is_some());
        let (old, new) = relax_takeoff_to_feasible(&mut p).expect("a workable distance");
        assert!(new > old);
        assert!(crate::solve::solve(&p).design.is_some());
        assert!(
            relax_takeoff_to_feasible(&mut p).is_none(),
            "already solves"
        );
    }
}

#[cfg(test)]
mod program_tests {
    use super::*;

    #[test]
    fn program_cases_are_added_and_replaced() {
        let mut p = crate::library::instantiate_by_id("fighter", &Default::default()).unwrap();
        let prog = Program {
            takeoff_distance_ft: Some(1500.0),
            service_ceiling: Some(Point {
                altitude_ft: 50000.0,
                mach: 0.9,
            }),
            ..Default::default()
        };
        let a = apply_program(&mut p, "fighter", &prog).unwrap();
        assert!(a.added.len() >= 2, "{a:?}");
        let n = p.constraints.len();
        let b = apply_program(&mut p, "fighter", &prog).unwrap();
        assert_eq!(b.replaced.len(), b.added.len());
        assert_eq!(p.constraints.len(), n);
        let takeoffs = p
            .constraints
            .iter()
            .filter(|c| matches!(c.kind, ConstraintKind::TakeoffRoll { .. }))
            .count();
        assert_eq!(takeoffs, 1, "old takeoff case must be replaced");
    }
}
