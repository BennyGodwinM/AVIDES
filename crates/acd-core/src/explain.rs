//! Deterministic design assistant: explains a solved design point in plain words.
//!
//! No external model is involved. Everything here is computed from the project and its
//! [`Solution`]: which requirements are active and why (from the physics of each kind), how
//! much the objective moves when each requirement is tightened or relaxed (finite differences
//! on the solver, a Lagrange-multiplier-like "cost of this requirement"), what pins the wing
//! loading, and a ranked list of levers that would move the design point.
//!
//! The sensitivities re-solve the project with one input perturbed. They use a reduced sweep
//! (the design point is refined by golden-section search, so the grid only has to bracket it),
//! and compare against a base solve on the same reduced sweep so grid noise cancels.

use crate::constraints::{Constraint, ConstraintKind};
use crate::project::Project;
use crate::solve::Solution;
use crate::units::{Dim, Length, Qty, Speed, UnitSystem};
use rayon::prelude::*;
use serde::Serialize;

/// Tightening step used for the central difference (fraction of the requirement value).
pub const STEP: f64 = 0.05;
/// Relaxation used for the "what would it save" suggestions.
pub const RELAX: f64 = 0.10;

/// One requirement (or W/S limit) with its role at the design point.
#[derive(Clone, Debug, Serialize)]
pub struct ConstraintCard {
    pub name: String,
    /// Sets the thrust loading at the design point (within 0.5 percent of the envelope).
    pub active: bool,
    /// True for stall and landing limits, which cap wing loading instead of setting thrust.
    pub wing_loading_limit: bool,
    /// The input that was perturbed, e.g. "takeoff distance 7000.0 ft"; None when it cannot be perturbed.
    pub knob: Option<String>,
    /// Required thrust (or power) loading at the design W/S, None for W/S limits or impossible.
    pub required_loading: Option<f64>,
    /// Slack to the envelope as a fraction of the design loading (0 when active).
    pub slack: Option<f64>,
    /// Plain-words reason this requirement matters (or does not).
    pub why: String,
    /// d(objective)/d(requirement): change in the objective (kg) per 1 percent tighter requirement.
    pub cost_per_percent: Option<f64>,
    /// Objective change (kg) when the requirement is relaxed by [`RELAX`]; negative saves mass.
    pub relax_delta: Option<f64>,
    /// The relaxed value, formatted, e.g. "7700.0 ft".
    pub relax_to: Option<String>,
}

/// What pins the wing loading.
#[derive(Clone, Debug, Serialize)]
pub struct WingLoadingDriver {
    /// Name of the binding ceiling, None when the optimum is interior.
    pub binding: Option<String>,
    pub text: String,
    /// Every ceiling with its margin to the design W/S (fraction of the ceiling).
    pub limits: Vec<(String, f64, f64)>,
}

/// A suggestion ranked by mass saved.
#[derive(Clone, Debug, Serialize)]
pub struct Lever {
    pub label: String,
    /// "requirement" or "assumption".
    pub category: &'static str,
    /// Objective change (kg) for the stated change; negative is a saving.
    pub delta: f64,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Explanation {
    pub objective_label: String,
    pub objective: f64,
    pub summary: String,
    /// Active first, then by absolute cost, then inactive by slack.
    pub cards: Vec<ConstraintCard>,
    pub wing_loading: WingLoadingDriver,
    /// Ranked by mass saved (largest saving first).
    pub levers: Vec<Lever>,
}

enum Fmt {
    Dim(Dim),
    Mach,
    Plain,
    Percent,
    /// Vertical speed: ft/min in imperial, m/s in SI.
    Rate,
}

/// The input of a constraint that defines how demanding it is.
struct Knob {
    label: &'static str,
    value: f64,
    fmt: Fmt,
    /// +1 when a larger value is more demanding, -1 when a smaller one is.
    dir: f64,
}

fn knob(c: &Constraint) -> Option<Knob> {
    use ConstraintKind::*;
    let speed_knob = |mach: &Option<f64>, speed: &Option<Speed>| match (mach, speed) {
        (Some(m), _) => Some(Knob {
            label: "Mach number",
            value: *m,
            fmt: Fmt::Mach,
            dir: 1.0,
        }),
        (None, Some(v)) => Some(Knob {
            label: "speed",
            value: v.0,
            fmt: Fmt::Dim(Dim::Speed),
            dir: 1.0,
        }),
        _ => None,
    };
    match &c.kind {
        Cruise { mach, speed, .. } => speed_knob(mach, speed),
        Turn { n, .. } => Some(Knob {
            label: "load factor",
            value: *n,
            fmt: Fmt::Plain,
            dir: 1.0,
        }),
        Climb { rate, .. } => Some(Knob {
            label: "rate of climb",
            value: rate.0,
            fmt: Fmt::Rate,
            dir: 1.0,
        }),
        SpecificExcessPower { ps, n, .. } => {
            if ps.0 > 0.0 {
                Some(Knob {
                    label: "specific excess power",
                    value: ps.0,
                    fmt: Fmt::Rate,
                    dir: 1.0,
                })
            } else {
                Some(Knob {
                    label: "load factor",
                    value: *n,
                    fmt: Fmt::Plain,
                    dir: 1.0,
                })
            }
        }
        ClimbGradient {
            gradient,
            stall_rate_coefficient,
            ..
        } => match stall_rate_coefficient {
            Some(k) => Some(Knob {
                label: "stall-rate coefficient",
                value: *k,
                fmt: Fmt::Plain,
                dir: 1.0,
            }),
            None => Some(Knob {
                label: "climb gradient",
                value: *gradient,
                fmt: Fmt::Percent,
                dir: 1.0,
            }),
        },
        BalancedField { distance, .. } => Some(Knob {
            label: "balanced field length",
            value: distance.0,
            fmt: Fmt::Dim(Dim::Length),
            dir: -1.0,
        }),
        TakeoffRoll { distance, .. } => Some(Knob {
            label: "takeoff distance",
            value: distance.0,
            fmt: Fmt::Dim(Dim::Length),
            dir: -1.0,
        }),
        LandingRoll { distance, .. } => Some(Knob {
            label: "landing distance",
            value: distance.0,
            fmt: Fmt::Dim(Dim::Length),
            dir: -1.0,
        }),
        Stall { speed, .. } => Some(Knob {
            label: "stall speed",
            value: speed.0,
            fmt: Fmt::Dim(Dim::Speed),
            dir: -1.0,
        }),
    }
}

fn fmt_knob(k: &Knob, value: f64, u: UnitSystem) -> String {
    match k.fmt {
        Fmt::Dim(d) => u.fmt(d, value),
        Fmt::Mach => format!("M {value:.3}"),
        Fmt::Plain => format!("{value:.3}"),
        Fmt::Percent => format!("{:.2} %", value * 100.0),
        Fmt::Rate => fmt_rate(value, u),
    }
}

fn fmt_rate(v: f64, u: UnitSystem) -> String {
    match u {
        UnitSystem::Si => format!("{v:.2} m/s"),
        UnitSystem::Imperial => format!("{:.0} ft/min", v / 0.3048 * 60.0),
    }
}

/// Mass with enough digits for small sensitivities.
pub fn mass(u: UnitSystem, kg: f64) -> String {
    let (v, unit) = u.show(Dim::Mass, kg);
    let v = if v.abs() < 0.005 { 0.0 } else { v };
    if v.abs() >= 100.0 {
        format!("{v:.0} {unit}")
    } else {
        format!("{v:.2} {unit}")
    }
}

/// Copy of `c` with its knob scaled by `factor`.
fn scaled(c: &Constraint, factor: f64) -> Constraint {
    use ConstraintKind::*;
    let mut o = c.clone();
    match &mut o.kind {
        Cruise { mach, speed, .. } => match (mach.as_mut(), speed.as_mut()) {
            (Some(m), _) => *m *= factor,
            (None, Some(v)) => *v = Qty(v.0 * factor),
            _ => {}
        },
        Turn { n, .. } => *n *= factor,
        Climb { rate, .. } => *rate = Qty(rate.0 * factor),
        SpecificExcessPower { ps, n, .. } => {
            if ps.0 > 0.0 {
                *ps = Qty(ps.0 * factor);
            } else {
                *n *= factor;
            }
        }
        ClimbGradient {
            gradient,
            stall_rate_coefficient,
            ..
        } => match stall_rate_coefficient {
            Some(k) => *k *= factor,
            None => *gradient *= factor,
        },
        BalancedField { distance, .. }
        | TakeoffRoll { distance, .. }
        | LandingRoll { distance, .. } => *distance = Qty(distance.0 * factor),
        Stall { speed, .. } => *speed = Qty(speed.0 * factor),
    }
    o
}

/// Value of the requirement's knob after tightening by `t` (negative t relaxes).
fn factor(k: &Knob, t: f64) -> f64 {
    1.0 + k.dir * t
}

/// Fast solve: reduced sweep, same method as the project.
fn quick(p: &Project) -> Option<f64> {
    let mut q = p.clone();
    q.sweep.n_ws = q.sweep.n_ws.clamp(40, 200);
    q.sweep.n_loading = 2;
    crate::solve::solve_live_with(&q, q.method)
        .design
        .map(|d| d.objective)
}

fn with_constraint(p: &Project, idx: usize, c: Constraint) -> Project {
    let mut q = p.clone();
    q.constraints[idx] = c;
    q
}

/// Plain-words physics for one requirement.
fn why(c: &Constraint, p: &Project, active: bool, u: UnitSystem) -> String {
    use ConstraintKind::*;
    let alt = |a: &Length| u.fmt(Dim::Length, a.0);
    let thrust = if p.propulsion.is_propeller() {
        "power"
    } else {
        "thrust"
    };
    let body = match &c.kind {
        TakeoffRoll { distance, altitude, .. } => format!(
            "The aircraft must accelerate to lift-off speed and rotate within {} at {}. Acceleration comes from {thrust} minus drag and rolling friction, so a short field needs a large {thrust} loading, and a heavier wing loading raises the lift-off speed and makes it worse.",
            u.fmt(Dim::Length, distance.0), alt(altitude)),
        BalancedField { distance, engines, .. } => format!(
            "The accelerate-stop and one-engine-out continued takeoff must both fit in {}. Losing one of {engines} engines at V1 removes a share of the thrust while the aircraft still has to climb to the screen height, so the field length sizes the installed {thrust}.",
            u.fmt(Dim::Length, distance.0)),
        LandingRoll { distance, .. } => format!(
            "The landing roll must stop within {}. Touchdown speed grows with the square root of wing loading, so this caps W/S rather than {thrust}.",
            u.fmt(Dim::Length, distance.0)),
        Stall { speed, configuration, .. } => format!(
            "Stall speed must stay below {} ({configuration:?} configuration). Stall speed rises with the square root of W/S over CLmax, so this caps W/S; more CLmax or more wing area relaxes it.",
            u.fmt(Dim::Speed, speed.0)),
        Cruise { altitude, .. } => format!(
            "In steady level flight at {} thrust must balance drag: parasite drag grows with q, induced drag grows with W/S over q. This sets the {thrust} loading needed to hold the cruise condition.",
            alt(altitude)),
        Turn { n, altitude, .. } => format!(
            "A sustained {n:.1} g turn at {} loads the wing {n:.1} times, so induced drag rises with n squared. The {thrust} loading must overcome that extra drag without losing speed.",
            alt(altitude)),
        Climb { rate, altitude, .. } => format!(
            "Climbing at {} at {} needs excess {thrust} equal to weight times the climb rate over speed, on top of drag.",
            fmt_rate(rate.0, u), alt(altitude)),
        SpecificExcessPower { altitude, n, .. } => format!(
            "Specific excess power at {n:.1} g and {} is the energy-maneuverability requirement: {thrust} beyond drag at that load factor.",
            alt(altitude)),
        ClimbGradient { gradient, speed_factor, .. } => format!(
            "A {:.1} percent climb gradient flown at {speed_factor:.2} times the stall speed (regulatory climb segment): required T/W is the gradient plus the drag-to-lift ratio at that speed, so it does not depend on wing loading.",
            gradient * 100.0),
    };
    if active {
        format!("Active. {body}")
    } else if c.is_wing_loading_limit() {
        format!("Not binding. {body}")
    } else {
        format!("Slack, not driving the design. {body}")
    }
}

/// Explain `sol` (the solution of `p` under `p.method`). Returns None when there is no design point.
pub fn explain(p: &Project, sol: &Solution, u: UnitSystem) -> Option<Explanation> {
    let d = sol.design.as_ref()?;
    let base = quick(p)?;
    let ceilings = &sol.wing_loading_limits;

    // Per-constraint finite differences in parallel.
    let cards: Vec<ConstraintCard> = p
        .constraints
        .iter()
        .enumerate()
        .filter(|(_, c)| c.enabled)
        .collect::<Vec<_>>()
        .par_iter()
        .map(|(idx, c)| {
            let wl = c.is_wing_loading_limit();
            let req = d
                .per_constraint
                .iter()
                .find(|(n, _)| *n == c.name)
                .and_then(|(_, v)| *v);
            let ceiling = ceilings.iter().find(|(n, _)| *n == c.name).map(|x| x.1);
            let active = if wl {
                ceiling.is_some_and(|w| d.ws >= w * 0.995)
            } else {
                d.active.contains(&c.name)
            };
            let slack = req.map(|r| ((d.loading - r) / d.loading.max(1e-12)).max(0.0));
            let mut card = ConstraintCard {
                name: c.name.clone(),
                active,
                wing_loading_limit: wl,
                knob: None,
                required_loading: req,
                slack,
                why: why(c, p, active, u),
                cost_per_percent: None,
                relax_delta: None,
                relax_to: None,
            };
            if let Some(k) = knob(c) {
                card.knob = Some(format!("{} {}", k.label, fmt_knob(&k, k.value, u)));
                let obj = |t: f64| quick(&with_constraint(p, *idx, scaled(c, factor(&k, t))));
                let (tight, loose) = (obj(STEP), obj(-STEP));
                card.cost_per_percent = match (tight, loose) {
                    (Some(a), Some(b)) => Some((a - b) / (2.0 * STEP * 100.0)),
                    (Some(a), None) => Some((a - base) / (STEP * 100.0)),
                    (None, Some(b)) => Some((base - b) / (STEP * 100.0)),
                    _ => None,
                };
                if let Some(o) = obj(-RELAX) {
                    card.relax_delta = Some(o - base);
                    card.relax_to = Some(fmt_knob(&k, k.value * factor(&k, -RELAX), u));
                }
            }
            card
        })
        .collect();

    let mut cards = cards;
    cards.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| {
                let (x, y) = (
                    a.cost_per_percent.map_or(0.0, f64::abs),
                    b.cost_per_percent.map_or(0.0, f64::abs),
                );
                y.total_cmp(&x)
            })
            .then_with(|| {
                a.slack
                    .unwrap_or(f64::MAX)
                    .total_cmp(&b.slack.unwrap_or(f64::MAX))
            })
    });

    let wing_loading = wing_loading_driver(sol, d.ws, u);
    let mut levers = levers(p, base, &cards, u);
    levers.sort_by(|a, b| a.delta.total_cmp(&b.delta));

    let active: Vec<&str> = cards
        .iter()
        .filter(|c| c.active)
        .map(|c| c.name.as_str())
        .collect();
    let top = cards
        .iter()
        .filter(|c| c.cost_per_percent.is_some_and(|v| v.abs() > 0.0))
        .max_by(|a, b| {
            let f = |c: &ConstraintCard| c.cost_per_percent.map_or(0.0, f64::abs);
            f(a).total_cmp(&f(b))
        });
    let mut summary = format!(
        "The lightest design has {} {}. {} the design: {}.",
        sol.objective_label,
        mass(u, d.objective),
        if active.len() == 1 {
            "One requirement drives"
        } else {
            "These requirements drive"
        },
        if active.is_empty() {
            "none (a wing-loading limit pins it)".to_string()
        } else {
            active.join(", ")
        }
    );
    if let Some(t) = top {
        summary.push_str(&format!(
            " The most expensive requirement is \"{}\": each 1 percent tighter costs {}.",
            t.name,
            mass(u, t.cost_per_percent.unwrap_or(0.0).abs())
        ));
    }

    Some(Explanation {
        objective_label: sol.objective_label.clone(),
        objective: d.objective,
        summary,
        cards,
        wing_loading,
        levers,
    })
}

fn wing_loading_driver(sol: &Solution, ws: f64, u: UnitSystem) -> WingLoadingDriver {
    let limits: Vec<(String, f64, f64)> = sol
        .wing_loading_limits
        .iter()
        .map(|(n, w)| (n.clone(), *w, (w - ws) / w))
        .collect();
    let binding = limits
        .iter()
        .filter(|l| l.2 <= 0.005)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|l| l.0.clone());
    let text = match &binding {
        Some(n) => format!(
            "Wing loading is pinned at {} by \"{n}\". The objective would still fall at a higher W/S (smaller, lighter wing), but this limit stops it. Relaxing that limit is the only way to move the point along W/S.",
            u.fmt(Dim::WingLoading, ws)
        ),
        None => {
            let nearest = limits
                .iter()
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .map(|l| format!(" Nearest ceiling: \"{}\" with {:.0} percent margin.", l.0, l.2 * 100.0))
                .unwrap_or_default();
            format!(
                "Wing loading {} is an interior optimum: a higher W/S shrinks the wing but raises the thrust and fuel the active requirements demand, and a lower W/S does the reverse. No wing-loading ceiling binds.{nearest}",
                u.fmt(Dim::WingLoading, ws)
            )
        }
    };
    WingLoadingDriver {
        binding,
        text,
        limits,
    }
}

fn levers(p: &Project, base: f64, cards: &[ConstraintCard], u: UnitSystem) -> Vec<Lever> {
    let mut out: Vec<Lever> = Vec::new();
    for c in cards {
        if let (Some(dl), Some(to), Some(k)) = (c.relax_delta, &c.relax_to, &c.knob) {
            if dl.abs() > 1e-9 {
                out.push(Lever {
                    label: c.name.clone(),
                    category: "requirement",
                    delta: dl,
                    text: format!(
                        "Relax \"{}\" by {:.0} percent ({k} -> {to}): {} {}.",
                        c.name,
                        RELAX * 100.0,
                        if dl < 0.0 { "saves" } else { "adds" },
                        mass(u, dl.abs())
                    ),
                });
            }
        }
    }
    // Vehicle assumptions: improve each by 10 percent and re-solve.
    type Edit = Box<dyn Fn(&mut Project) + Sync>;
    let mut edits: Vec<(&str, &str, Edit)> = vec![
        (
            "takeoff CLmax",
            "raise takeoff CLmax 10 percent (better flaps)",
            Box::new(|q| q.aero.cl_max_takeoff *= 1.1),
        ),
        (
            "landing CLmax",
            "raise landing CLmax 10 percent",
            Box::new(|q| q.aero.cl_max_landing *= 1.1),
        ),
        (
            "clean CLmax",
            "raise clean CLmax 10 percent",
            Box::new(|q| q.aero.cl_max_clean *= 1.1),
        ),
        (
            "wing mass per area",
            "cut wing mass per unit area 10 percent (lighter structure)",
            Box::new(|q| q.masses.wing_mass_per_area *= 0.9),
        ),
        (
            "engine T/W",
            "raise engine thrust-to-weight 10 percent",
            Box::new(|q| q.masses.engine_specific *= 1.1),
        ),
        (
            "fixed fraction",
            "cut the fixed-weight fraction 10 percent",
            Box::new(|q| q.masses.fixed_fraction *= 0.9),
        ),
    ];
    if p.aero_buildup.is_none() && p.aero_cfd.is_none() {
        edits.push((
            "CD0",
            "cut zero-lift drag CD0 10 percent",
            Box::new(|q| q.aero.cd0 *= 0.9),
        ));
        edits.push((
            "induced drag K1",
            "cut induced-drag factor K1 10 percent (higher aspect ratio)",
            Box::new(|q| q.aero.k1 *= 0.9),
        ));
    }
    let res: Vec<Option<Lever>> = edits
        .par_iter()
        .map(|(label, text, f)| {
            let mut q = p.clone();
            f(&mut q);
            let o = quick(&q)?;
            let dl = o - base;
            (dl.abs() > 1e-9).then(|| Lever {
                label: label.to_string(),
                category: "assumption",
                delta: dl,
                text: format!(
                    "{}: {} {}.",
                    capitalise(text),
                    if dl < 0.0 { "saves" } else { "adds" },
                    mass(u, dl.abs())
                ),
            })
        })
        .collect();
    out.extend(res.into_iter().flatten());
    out
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// Plain-text rendering used by the CLI.
pub fn to_text(e: &Explanation, u: UnitSystem) -> String {
    let mut s = String::new();
    s.push_str(&format!("{}\n\n", e.summary));
    s.push_str("Requirements, most expensive first\n");
    for (i, c) in e.cards.iter().enumerate() {
        s.push_str(&format!(
            "{}. {}{}\n",
            i + 1,
            c.name,
            if c.active { "  [ACTIVE]" } else { "" }
        ));
        s.push_str(&format!("   {}\n", c.why));
        if let Some(k) = &c.knob {
            s.push_str(&format!("   input: {k}\n"));
        }
        if let Some(v) = c.cost_per_percent {
            s.push_str(&format!("   cost: {} per +1 percent tighter\n", mass(u, v)));
        }
        if let (Some(dl), Some(to)) = (c.relax_delta, &c.relax_to) {
            s.push_str(&format!(
                "   relax 10 percent to {to}: {}{}\n",
                if dl < -1e-9 {
                    "saves "
                } else if dl > 1e-9 {
                    "adds "
                } else {
                    "changes nothing: "
                },
                mass(u, dl.abs())
            ));
        }
        if let Some(sl) = c.slack {
            if !c.active {
                s.push_str(&format!(
                    "   slack: {:.0} percent of the design loading\n",
                    sl * 100.0
                ));
            }
        }
    }
    s.push_str(&format!("\nWing loading\n   {}\n", e.wing_loading.text));
    s.push_str("\nWhat would move the design point (largest saving first)\n");
    for (i, l) in e.levers.iter().enumerate() {
        s.push_str(&format!("{}. [{}] {}\n", i + 1, l.category, l.text));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solve::solve;

    fn run(src: &str) -> (Project, Explanation) {
        let p = Project::from_toml(src).unwrap();
        let s = solve(&p);
        let e = explain(&p, &s, p.units).expect("feasible example");
        (p, e)
    }

    #[test]
    fn fighter_has_active_cards_with_positive_costs() {
        let (p, e) = run(include_str!("../../../examples/fighter.toml"));
        let s = solve(&p);
        let d = s.design.unwrap();
        assert!(!d.active.is_empty());
        let active: Vec<_> = e
            .cards
            .iter()
            .filter(|c| c.active && !c.wing_loading_limit)
            .collect();
        assert!(!active.is_empty());
        // Tightening an active requirement never reduces the minimum weight, and costs something.
        for c in &active {
            let v = c.cost_per_percent.expect("active requirement has a knob");
            assert!(v > 0.0, "{} cost {v}", c.name);
            assert!(c.relax_delta.unwrap() < 0.0, "{} relax", c.name);
        }
        // Active cards come first; summary names them.
        assert!(e.cards[0].active);
        assert!(e.summary.contains(&active[0].name) || e.summary.contains("pins"));
        assert!(!e.levers.is_empty());
        assert!(e.levers.windows(2).all(|w| w[0].delta <= w[1].delta));
    }

    #[test]
    fn slack_requirements_cost_nothing() {
        let (_, e) = run(include_str!("../../../examples/fighter.toml"));
        for c in e
            .cards
            .iter()
            .filter(|c| !c.active && !c.wing_loading_limit)
        {
            if c.slack.is_some_and(|s| s > 0.2) {
                assert!(
                    c.cost_per_percent.unwrap_or(0.0).abs() < 1.0,
                    "{} should be free but costs {:?}",
                    c.name,
                    c.cost_per_percent
                );
            }
        }
    }

    #[test]
    fn transport_explains_field_length_or_wing_loading() {
        let (_, e) = run(include_str!("../../../examples/class_transport.toml"));
        assert!(e.cards.iter().any(|c| c.active || c.wing_loading_limit));
        assert!(!e.wing_loading.text.is_empty());
        assert!(e.cards.iter().all(|c| !c.why.is_empty()));
        let text = to_text(&e, UnitSystem::Imperial);
        assert!(text.contains("Wing loading"));
        assert!(text.contains("What would move the design point"));
    }

    #[test]
    fn finite_difference_matches_a_direct_resolve() {
        let (p, e) = run(include_str!("../../../examples/fighter.toml"));
        let c = e
            .cards
            .iter()
            .find(|c| c.active && !c.wing_loading_limit)
            .unwrap();
        let idx = p.constraints.iter().position(|x| x.name == c.name).unwrap();
        let k = knob(&p.constraints[idx]).unwrap();
        let base = quick(&p).unwrap();
        let up = quick(&with_constraint(
            &p,
            idx,
            scaled(&p.constraints[idx], factor(&k, 0.01)),
        ))
        .unwrap();
        let direct = up - base;
        let fd = c.cost_per_percent.unwrap();
        assert!(
            (direct - fd).abs() <= 0.35 * fd.abs() + 1.0,
            "direct {direct} fd {fd}"
        );
    }

    #[test]
    fn no_design_gives_none() {
        let mut p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        p.masses.fixed_fraction = 0.99;
        let s = solve(&p);
        assert!(explain(&p, &s, p.units).is_none());
    }
}
