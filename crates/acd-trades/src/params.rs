//! Registry of the numeric project inputs a trade study can vary.
//!
//! Parameters are addressed by id: `aero.cd0`, `mass.payload`, `propulsion.eta`,
//! `mission.2.sfc`, `constraint.3.altitude`, `buildup.aspect_ratio`. Values are SI. Two
//! *virtual* parameters (`aero.ld_factor`, `mission.sfc_factor`, both baseline 1) scale the whole
//! drag polar or every segment SFC, which is how Raymer and Roskam state L/D and SFC trades.
//! `design.ws` and `design.loading` are design variables of the carpet and DOE tools (they fix the
//! design point instead of changing the project).

use crate::TradeError;
use acd_core::constraints::ConstraintKind;
use acd_core::mission::Segment;
use acd_core::propulsion::Propulsion;
use acd_core::units::Dim;
use acd_core::Project;
use serde::Serialize;

/// One adjustable input.
#[derive(Clone, Debug, Serialize)]
pub struct ParamInfo {
    pub id: String,
    pub label: String,
    /// Group heading for pickers: Aerodynamics, Propulsion, Masses, Mission, Constraints, Virtual.
    pub group: &'static str,
    /// Physical dimension for unit conversion; `None` is dimensionless.
    #[serde(skip)]
    pub dim: Option<Dim>,
    /// Dimension name for exports: length, speed, mass, time, sfc, ... or none.
    pub dim_name: Option<&'static str>,
    /// Current value (SI).
    pub value: f64,
    /// Virtual multipliers and design variables are left out of the tornado by default.
    pub is_virtual: bool,
}

struct Slot<'a> {
    id: String,
    label: String,
    group: &'static str,
    dim: Option<Dim>,
    v: &'a mut f64,
}

fn push<'a>(
    out: &mut Vec<Slot<'a>>,
    id: String,
    label: String,
    group: &'static str,
    dim: Option<Dim>,
    v: &'a mut f64,
) {
    out.push(Slot {
        id,
        label,
        group,
        dim,
        v,
    });
}

fn constraint_slots<'a>(
    out: &mut Vec<Slot<'a>>,
    idx: usize,
    c: &'a mut acd_core::constraints::Constraint,
) {
    let name = c.name.clone();
    let id = |f: &str| format!("constraint.{idx}.{f}");
    let lab = |f: &str| format!("{name}: {f}");
    const G: &str = "Constraints";
    macro_rules! q {
        ($f:literal, $l:literal, $d:expr, $v:expr) => {
            push(out, id($f), lab($l), G, $d, $v)
        };
    }
    match &mut c.kind {
        ConstraintKind::Cruise {
            altitude,
            mach,
            speed,
        } => {
            q!("altitude", "altitude", Some(Dim::Length), &mut altitude.0);
            if let Some(m) = mach {
                q!("mach", "Mach", None, m);
            }
            if let Some(s) = speed {
                q!("speed", "speed", Some(Dim::Speed), &mut s.0);
            }
        }
        ConstraintKind::Turn {
            altitude,
            mach,
            speed,
            n,
        } => {
            q!("altitude", "altitude", Some(Dim::Length), &mut altitude.0);
            if let Some(m) = mach {
                q!("mach", "Mach", None, m);
            }
            if let Some(s) = speed {
                q!("speed", "speed", Some(Dim::Speed), &mut s.0);
            }
            q!("n", "load factor", None, n);
        }
        ConstraintKind::Climb {
            altitude,
            mach,
            speed,
            rate,
        } => {
            q!("altitude", "altitude", Some(Dim::Length), &mut altitude.0);
            if let Some(m) = mach {
                q!("mach", "Mach", None, m);
            }
            if let Some(s) = speed {
                q!("speed", "speed", Some(Dim::Speed), &mut s.0);
            }
            q!("rate", "rate of climb", Some(Dim::Speed), &mut rate.0);
        }
        ConstraintKind::SpecificExcessPower {
            altitude,
            mach,
            speed,
            n,
            ps,
        } => {
            q!("altitude", "altitude", Some(Dim::Length), &mut altitude.0);
            if let Some(m) = mach {
                q!("mach", "Mach", None, m);
            }
            if let Some(s) = speed {
                q!("speed", "speed", Some(Dim::Speed), &mut s.0);
            }
            q!("n", "load factor", None, n);
            q!("ps", "excess power Ps", Some(Dim::Speed), &mut ps.0);
        }
        ConstraintKind::ClimbGradient {
            altitude,
            gradient,
            speed_factor,
            stall_rate_coefficient,
            ..
        } => {
            q!("altitude", "altitude", Some(Dim::Length), &mut altitude.0);
            if stall_rate_coefficient.is_none() {
                q!("gradient", "climb gradient", None, gradient);
            }
            q!("speed_factor", "speed / stall speed", None, speed_factor);
        }
        ConstraintKind::BalancedField {
            altitude,
            distance,
            v2_speed_factor,
            run_factor,
            ..
        } => {
            q!("altitude", "altitude", Some(Dim::Length), &mut altitude.0);
            q!(
                "distance",
                "field length",
                Some(Dim::Length),
                &mut distance.0
            );
            q!("v2_speed_factor", "V2 / stall speed", None, v2_speed_factor);
            q!("run_factor", "run factor kT", None, run_factor);
        }
        ConstraintKind::TakeoffRoll {
            altitude,
            distance,
            mu,
            liftoff_speed_factor,
            rotation_time,
            obstacle_height,
        } => {
            q!("altitude", "altitude", Some(Dim::Length), &mut altitude.0);
            q!(
                "distance",
                "ground roll",
                Some(Dim::Length),
                &mut distance.0
            );
            q!("mu", "rolling friction", None, mu);
            q!(
                "liftoff_speed_factor",
                "liftoff / stall speed",
                None,
                liftoff_speed_factor
            );
            q!(
                "rotation_time",
                "rotation time",
                Some(Dim::Time),
                rotation_time
            );
            if let Some(h) = obstacle_height {
                q!(
                    "obstacle_height",
                    "obstacle height",
                    Some(Dim::Length),
                    &mut h.0
                );
            }
        }
        ConstraintKind::LandingRoll {
            altitude,
            distance,
            decel_g,
            touchdown_speed_factor,
            free_roll_time,
            braking_mu,
            reverse_thrust,
            chute_cd,
            ..
        } => {
            q!("altitude", "altitude", Some(Dim::Length), &mut altitude.0);
            q!(
                "distance",
                "landing roll",
                Some(Dim::Length),
                &mut distance.0
            );
            q!("decel_g", "deceleration (g)", None, decel_g);
            q!(
                "touchdown_speed_factor",
                "touchdown / stall speed",
                None,
                touchdown_speed_factor
            );
            q!(
                "free_roll_time",
                "free-roll time",
                Some(Dim::Time),
                free_roll_time
            );
            q!("braking_mu", "braking friction", None, braking_mu);
            q!("reverse_thrust", "reverse thrust", None, reverse_thrust);
            q!("chute_cd", "chute drag", None, chute_cd);
        }
        ConstraintKind::Stall {
            altitude, speed, ..
        } => {
            q!("altitude", "altitude", Some(Dim::Length), &mut altitude.0);
            q!("speed", "stall speed", Some(Dim::Speed), &mut speed.0);
        }
    }
    q!("beta", "weight fraction beta", None, &mut c.beta);
    q!("cdr", "extra drag CDR", None, &mut c.cdr);
    q!(
        "thrust_factor",
        "throttle factor",
        None,
        &mut c.thrust_factor
    );
}

fn slots(p: &mut Project) -> Vec<Slot<'_>> {
    let mut out: Vec<Slot> = Vec::new();
    // Aerodynamics. The polar comes from the CFD block, else the drag buildup, else [aero].
    let a = &mut p.aero;
    const AERO: &str = "Aerodynamics";
    if let Some(c) = p.aero_cfd.as_mut() {
        push(
            &mut out,
            "aero.cd0".into(),
            "CD0 (CFD polar)".into(),
            AERO,
            None,
            &mut c.cd0,
        );
        push(
            &mut out,
            "aero.k1".into(),
            "K1 induced drag (CFD polar)".into(),
            AERO,
            None,
            &mut c.k1,
        );
    } else if let Some(b) = p.aero_buildup.as_mut() {
        push(
            &mut out,
            "buildup.aspect_ratio".into(),
            "aspect ratio (drag buildup)".into(),
            AERO,
            None,
            &mut b.aspect_ratio,
        );
        push(
            &mut out,
            "buildup.le_sweep_deg".into(),
            "LE sweep (deg, drag buildup)".into(),
            AERO,
            None,
            &mut b.le_sweep_deg,
        );
        push(
            &mut out,
            "buildup.misc_d_over_q".into(),
            "misc drag D/q (m2)".into(),
            AERO,
            None,
            &mut b.buildup.misc_d_over_q,
        );
        push(
            &mut out,
            "buildup.leakage_fraction".into(),
            "leakage and protuberance".into(),
            AERO,
            None,
            &mut b.buildup.leakage_fraction,
        );
    } else {
        push(
            &mut out,
            "aero.cd0".into(),
            "CD0 zero-lift drag".into(),
            AERO,
            None,
            &mut a.cd0,
        );
        push(
            &mut out,
            "aero.k1".into(),
            "K1 induced drag".into(),
            AERO,
            None,
            &mut a.k1,
        );
        push(
            &mut out,
            "aero.k2".into(),
            "K2 drag polar".into(),
            AERO,
            None,
            &mut a.k2,
        );
    }
    push(
        &mut out,
        "aero.cl_max_clean".into(),
        "CLmax clean".into(),
        AERO,
        None,
        &mut a.cl_max_clean,
    );
    push(
        &mut out,
        "aero.cl_max_takeoff".into(),
        "CLmax takeoff".into(),
        AERO,
        None,
        &mut a.cl_max_takeoff,
    );
    push(
        &mut out,
        "aero.cl_max_landing".into(),
        "CLmax landing".into(),
        AERO,
        None,
        &mut a.cl_max_landing,
    );
    push(
        &mut out,
        "aero.delta_cd0_takeoff".into(),
        "takeoff CD0 increment".into(),
        AERO,
        None,
        &mut a.delta_cd0_takeoff,
    );

    match &mut p.propulsion {
        Propulsion::HighBypass { throttle_ratio, .. }
        | Propulsion::LowBypassDry { throttle_ratio, .. }
        | Propulsion::LowBypassMax { throttle_ratio, .. }
        | Propulsion::Turbojet { throttle_ratio, .. } => push(
            &mut out,
            "propulsion.throttle_ratio".into(),
            "throttle ratio (lapse break)".into(),
            "Propulsion",
            None,
            throttle_ratio,
        ),
        Propulsion::Propeller { eta, .. } => push(
            &mut out,
            "propulsion.eta".into(),
            "propeller efficiency".into(),
            "Propulsion",
            None,
            eta,
        ),
    }

    let m = &mut p.masses;
    const MS: &str = "Masses";
    push(
        &mut out,
        "mass.payload".into(),
        "payload and crew".into(),
        MS,
        Some(Dim::Mass),
        &mut m.payload.0,
    );
    push(
        &mut out,
        "mass.fixed_fraction".into(),
        "fixed mass fraction".into(),
        MS,
        None,
        &mut m.fixed_fraction,
    );
    push(
        &mut out,
        "mass.wing_mass_per_area".into(),
        "wing mass per area (kg/m2)".into(),
        MS,
        None,
        &mut m.wing_mass_per_area,
    );
    push(
        &mut out,
        "mass.engine_specific".into(),
        "engine specific T/W (P/W)".into(),
        MS,
        None,
        &mut m.engine_specific,
    );
    push(
        &mut out,
        "mass.fuel_reserve_factor".into(),
        "fuel reserve factor".into(),
        MS,
        None,
        &mut m.fuel_reserve_factor,
    );

    const MI: &str = "Mission";
    for (i, s) in p.mission.iter_mut().enumerate() {
        match s {
            Segment::Fixed { name, fraction } => push(
                &mut out,
                format!("mission.{i}.fraction"),
                format!("{name}: weight fraction"),
                MI,
                None,
                fraction,
            ),
            Segment::Climb { name, mach } => push(
                &mut out,
                format!("mission.{i}.mach"),
                format!("{name}: Mach"),
                MI,
                None,
                mach,
            ),
            Segment::Combat {
                name,
                duration,
                thrust_ratio,
                sfc,
            }
            | Segment::Hover {
                name,
                duration,
                thrust_ratio,
                sfc,
            } => {
                push(
                    &mut out,
                    format!("mission.{i}.duration"),
                    format!("{name}: duration"),
                    MI,
                    Some(Dim::Time),
                    &mut duration.0,
                );
                push(
                    &mut out,
                    format!("mission.{i}.thrust_ratio"),
                    format!("{name}: thrust ratio T/W"),
                    MI,
                    None,
                    thrust_ratio,
                );
                push(
                    &mut out,
                    format!("mission.{i}.sfc"),
                    format!("{name}: SFC"),
                    MI,
                    Some(Dim::Sfc),
                    &mut sfc.0,
                );
            }
            Segment::Cruise {
                name,
                range,
                altitude,
                mach,
                speed,
                sfc,
            } => {
                push(
                    &mut out,
                    format!("mission.{i}.range"),
                    format!("{name}: range"),
                    MI,
                    Some(Dim::Length),
                    &mut range.0,
                );
                push(
                    &mut out,
                    format!("mission.{i}.altitude"),
                    format!("{name}: altitude"),
                    MI,
                    Some(Dim::Length),
                    &mut altitude.0,
                );
                if let Some(v) = mach {
                    push(
                        &mut out,
                        format!("mission.{i}.mach"),
                        format!("{name}: Mach"),
                        MI,
                        None,
                        v,
                    );
                }
                if let Some(v) = speed {
                    push(
                        &mut out,
                        format!("mission.{i}.speed"),
                        format!("{name}: speed"),
                        MI,
                        Some(Dim::Speed),
                        &mut v.0,
                    );
                }
                push(
                    &mut out,
                    format!("mission.{i}.sfc"),
                    format!("{name}: SFC"),
                    MI,
                    Some(Dim::Sfc),
                    &mut sfc.0,
                );
            }
            Segment::Loiter {
                name,
                endurance,
                sfc,
                ..
            } => {
                push(
                    &mut out,
                    format!("mission.{i}.endurance"),
                    format!("{name}: endurance"),
                    MI,
                    Some(Dim::Time),
                    &mut endurance.0,
                );
                push(
                    &mut out,
                    format!("mission.{i}.sfc"),
                    format!("{name}: SFC"),
                    MI,
                    Some(Dim::Sfc),
                    &mut sfc.0,
                );
            }
        }
    }
    for (i, c) in p.constraints.iter_mut().enumerate() {
        if c.enabled {
            constraint_slots(&mut out, i, c);
        }
    }
    out
}

fn dim_name(d: Option<Dim>) -> Option<&'static str> {
    d.map(|d| match d {
        Dim::Length => "length",
        Dim::Speed => "speed",
        Dim::Mass => "mass",
        Dim::Force => "force",
        Dim::Time => "time",
        Dim::Area => "area",
        Dim::WingLoading => "wing_loading",
        Dim::Sfc => "sfc",
        Dim::Weight => "weight",
        Dim::Density => "density",
        Dim::Pressure => "pressure",
        Dim::Moment | Dim::MomentNm => "moment",
        Dim::Volume => "volume",
        Dim::SmallArea => "area",
        Dim::MassFlow => "mass_flow",
        Dim::SfcMass => "sfc",
        Dim::ArealDensity => "areal_density",
        Dim::ClimbRate => "climb_rate",
        Dim::Range => "range",
        Dim::AltKilo => "altitude",
    })
}

const VIRTUAL: &[(&str, &str)] = &[
    ("aero.ld_factor", "L/D multiplier (whole polar)"),
    ("mission.sfc_factor", "SFC multiplier (all segments)"),
];
/// Design-point variables for carpet and DOE (not project fields).
pub const DESIGN_WS: &str = "design.ws";
pub const DESIGN_LOADING: &str = "design.loading";

/// True for ids that fix the design point rather than change the project.
pub fn is_design_var(id: &str) -> bool {
    id == DESIGN_WS || id == DESIGN_LOADING
}

/// Every adjustable input of the project, in a stable order. Zero-valued inputs are listed too
/// (a relative perturbation of zero changes nothing, so the tornado skips them).
pub fn list_params(p: &Project) -> Vec<ParamInfo> {
    let mut q = p.clone();
    let mut v: Vec<ParamInfo> = slots(&mut q)
        .into_iter()
        .map(|s| ParamInfo {
            id: s.id,
            label: s.label,
            group: s.group,
            dim: s.dim,
            dim_name: dim_name(s.dim),
            value: *s.v,
            is_virtual: false,
        })
        .collect();
    for (id, label) in VIRTUAL {
        v.push(ParamInfo {
            id: (*id).into(),
            label: (*label).into(),
            group: "Virtual",
            dim: None,
            dim_name: None,
            value: 1.0,
            is_virtual: true,
        });
    }
    v
}

/// Current value of a parameter (SI). Virtual multipliers read 1.
pub fn get_param(p: &Project, id: &str) -> Option<f64> {
    list_params(p)
        .into_iter()
        .find(|x| x.id == id)
        .map(|x| x.value)
}

/// Scale the whole drag polar so L/D rises by `f` at every lift coefficient.
fn apply_ld_factor(p: &mut Project, f: f64) -> Result<(), TradeError> {
    if !(f > 0.0) {
        return Err("L/D multiplier must be positive".to_string().into());
    }
    let mut a = p.effective_aero();
    a.cd0 /= f;
    a.k1 /= f;
    a.k2 /= f;
    a.delta_cd0_takeoff /= f;
    p.aero = a;
    p.aero_buildup = None;
    p.aero_cfd = None;
    Ok(())
}

fn apply_sfc_factor(p: &mut Project, f: f64) -> Result<(), TradeError> {
    if !(f > 0.0) {
        return Err("SFC multiplier must be positive".to_string().into());
    }
    for s in &mut p.mission {
        match s {
            Segment::Cruise { sfc, .. }
            | Segment::Loiter { sfc, .. }
            | Segment::Combat { sfc, .. }
            | Segment::Hover { sfc, .. } => sfc.0 *= f,
            Segment::Fixed { .. } | Segment::Climb { .. } => {}
        }
    }
    Ok(())
}

/// Set a parameter in place. Virtual multipliers are applied relative to the project as given, so
/// call them on a fresh clone of the baseline. The result is not validated; use
/// [`Project::validate`] when the value may be out of range.
pub fn set_param(p: &mut Project, id: &str, value: f64) -> Result<(), TradeError> {
    match id {
        "aero.ld_factor" => return apply_ld_factor(p, value),
        "mission.sfc_factor" => return apply_sfc_factor(p, value),
        _ => {}
    }
    if is_design_var(id) {
        return Err(format!("{id} is a design variable, not a project field").into());
    }
    let mut sl = slots(p);
    match sl.iter_mut().find(|s| s.id == id) {
        Some(s) => {
            *s.v = value;
            Ok(())
        }
        None => Err(format!("unknown parameter '{id}'").into()),
    }
}

/// Short label for an id (falls back to the id).
pub fn label_of(p: &Project, id: &str) -> String {
    match id {
        DESIGN_WS => "wing loading W/S".into(),
        DESIGN_LOADING => "installed loading T/W (P/W)".into(),
        _ => list_params(p)
            .into_iter()
            .find(|x| x.id == id)
            .map(|x| x.label)
            .unwrap_or_else(|| id.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn lists_and_sets() {
        let mut p = fighter();
        let l = list_params(&p);
        assert!(l.iter().any(|x| x.id == "aero.cd0"));
        assert!(l.iter().any(|x| x.id == "mass.payload"));
        let cd0 = get_param(&p, "aero.cd0").unwrap();
        set_param(&mut p, "aero.cd0", cd0 * 1.1).unwrap();
        assert!((p.aero.cd0 - cd0 * 1.1).abs() < 1e-15);
        assert!(set_param(&mut p, "nope", 1.0).is_err());
    }

    #[test]
    fn ids_are_unique() {
        let p = fighter();
        let l = list_params(&p);
        let mut ids: Vec<_> = l.iter().map(|x| x.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), l.len());
    }

    #[test]
    fn ld_factor_scales_polar() {
        let mut p = fighter();
        let a0 = p.effective_aero();
        set_param(&mut p, "aero.ld_factor", 1.25).unwrap();
        assert!((p.aero.cd0 - a0.cd0 / 1.25).abs() < 1e-15);
    }

    #[test]
    fn buildup_exposes_aspect_ratio() {
        let p = Project::from_toml(include_str!("../../../examples/aero_buildup_fighter.toml"))
            .unwrap();
        let l = list_params(&p);
        assert!(l.iter().any(|x| x.id == "buildup.aspect_ratio"));
        assert!(!l.iter().any(|x| x.id == "aero.cd0"));
    }
}
