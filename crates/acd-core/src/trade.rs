//! Requirements trades: what a change in one requirement costs in takeoff weight, fuel, wing area,
//! installed thrust and cost.
//!
//! Each requirement (mission range, cruise Mach or speed, payload, takeoff or landing distance, or
//! the main value of a named constraint) is changed on its own, the whole project is re-solved with
//! the ordinary [`solve`] (the same minimum-objective design search `acd run` uses) and the sized
//! design is read back.  Points where no design closes are kept and flagged, not dropped.
//!
//! Two products:
//! * [`sweep`]: a table of design metrics against requirement value, with the marginal cost
//!   (change per unit step) between neighbouring points.
//! * [`sensitivity`]: a central difference about the baseline for each requirement, expressed per
//!   natural unit step (100 nmi, 0.1 Mach, ...) and as a dimensionless elasticity
//!   `(dW0/W0) / (dx/x)` so that unlike requirements can be ranked against each other.
//!
//! Metric definitions follow `pareto.rs` (cost is Raymer DAPCA IV through `cost::estimate`).
//! Everything is SI internally; [`Quantity::display`] converts for presentation.

use crate::constraints::{Constraint, ConstraintKind};
use crate::mission::Segment;
use crate::project::Project;
use crate::solve::solve;
use crate::units::{parse_quantity, Dim, UnitSystem};
use rayon::prelude::*;
use serde::Serialize;

/// What kind of number a requirement is, for parsing and display.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Quantity {
    /// Mission range: nmi (imperial) or km (SI).
    Range,
    Length,
    Speed,
    Mass,
    /// Mach number or a gradient (no unit).
    Dimensionless,
}

impl Quantity {
    /// Convert an SI value for display, returning `(value, unit)`.
    pub fn display(self, u: UnitSystem, si: f64) -> (f64, &'static str) {
        match (self, u) {
            (Quantity::Range, UnitSystem::Imperial) => (si / 1852.0, "nmi"),
            (Quantity::Range, UnitSystem::Si) => (si / 1000.0, "km"),
            (Quantity::Length, _) => u.show(Dim::Length, si),
            (Quantity::Speed, _) => u.show(Dim::Speed, si),
            (Quantity::Mass, _) => u.show(Dim::Mass, si),
            (Quantity::Dimensionless, _) => (si, ""),
        }
    }

    /// Parse `"350"` (display units) or `"350 nmi"` / `"350nmi"` (explicit unit) into SI.
    pub fn parse(self, u: UnitSystem, s: &str) -> Result<f64, String> {
        let s = s.trim();
        let split = s
            .find(|c: char| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E'))
            .unwrap_or(s.len());
        let (num, unit) = (s[..split].trim(), s[split..].trim());
        if !unit.is_empty() {
            let dim = match self {
                Quantity::Range | Quantity::Length => Dim::Length,
                Quantity::Speed => Dim::Speed,
                Quantity::Mass => Dim::Mass,
                Quantity::Dimensionless => return Err(format!("'{s}' takes no unit")),
            };
            return parse_quantity(&format!("{num} {unit}"), dim).map_err(|e| e.to_string());
        }
        let v: f64 = num
            .parse()
            .map_err(|_| format!("cannot parse number '{s}'"))?;
        if !v.is_finite() {
            return Err(format!("'{s}' is not finite"));
        }
        let (one, _) = self.display(u, 1.0);
        Ok(v / one)
    }

    /// Natural step used to quote marginal costs (SI): 100 nmi, 0.1 Mach, 10 kt, 100 kg, ...
    pub fn step(self, u: UnitSystem) -> f64 {
        match (self, u) {
            (Quantity::Range, UnitSystem::Imperial) => 100.0 * 1852.0,
            (Quantity::Range, UnitSystem::Si) => 100_000.0,
            (Quantity::Length, UnitSystem::Imperial) => 100.0 * 0.3048,
            (Quantity::Length, UnitSystem::Si) => 100.0,
            (Quantity::Speed, UnitSystem::Imperial) => 10.0 * 1852.0 / 3600.0,
            (Quantity::Speed, UnitSystem::Si) => 10.0,
            (Quantity::Mass, UnitSystem::Imperial) => 100.0 * 0.453_592_37,
            (Quantity::Mass, UnitSystem::Si) => 100.0,
            (Quantity::Dimensionless, _) => 0.1,
        }
    }
}

/// One requirement that can be varied on its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Requirement {
    /// Total cruise range; every cruise segment is scaled in proportion.
    Range,
    /// Mach number of every mission cruise segment.
    Mach,
    /// True airspeed of every mission cruise segment (replaces Mach).
    Speed,
    /// Payload mass.
    Payload,
    /// Distance of every `takeoff_roll` constraint.
    TakeoffDistance,
    /// Distance of every `landing_roll` constraint.
    LandingDistance,
    /// The main value of one named constraint (distance, speed, rate, gradient or Mach).
    Constraint(String),
}

impl Requirement {
    /// Parse a CLI token: `range`, `mach`, `speed`, `payload`, `takeoff`, `landing`, `constraint:<name>`.
    pub fn parse(s: &str) -> Result<Requirement, String> {
        let t = s.trim();
        if let Some(n) = t
            .strip_prefix("constraint:")
            .or_else(|| t.strip_prefix("constraint="))
        {
            return Ok(Requirement::Constraint(n.trim().to_string()));
        }
        match t.to_ascii_lowercase().as_str() {
            "range" => Ok(Requirement::Range),
            "mach" | "cruise_mach" => Ok(Requirement::Mach),
            "speed" | "cruise_speed" => Ok(Requirement::Speed),
            "payload" => Ok(Requirement::Payload),
            "takeoff" | "takeoff_distance" => Ok(Requirement::TakeoffDistance),
            "landing" | "landing_distance" => Ok(Requirement::LandingDistance),
            _ => Err(format!(
                "unknown requirement '{t}' (use range, mach, speed, payload, takeoff, landing, constraint:<name>)"
            )),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Requirement::Range => "mission range".into(),
            Requirement::Mach => "cruise Mach".into(),
            Requirement::Speed => "cruise speed".into(),
            Requirement::Payload => "payload".into(),
            Requirement::TakeoffDistance => "takeoff distance".into(),
            Requirement::LandingDistance => "landing distance".into(),
            Requirement::Constraint(n) => format!("constraint '{n}'"),
        }
    }

    /// Short key for CSV and CLI echo.
    pub fn key(&self) -> String {
        match self {
            Requirement::Range => "range".into(),
            Requirement::Mach => "mach".into(),
            Requirement::Speed => "speed".into(),
            Requirement::Payload => "payload".into(),
            Requirement::TakeoffDistance => "takeoff".into(),
            Requirement::LandingDistance => "landing".into(),
            Requirement::Constraint(n) => format!("constraint:{n}"),
        }
    }

    /// Baseline value (SI) and its quantity, or an error when the project has no such requirement.
    pub fn baseline(&self, p: &Project) -> Result<(f64, Quantity), String> {
        match self {
            Requirement::Range => {
                let r: f64 = cruises(p).map(|(_, r, _, _)| r).sum();
                if r > 0.0 {
                    Ok((r, Quantity::Range))
                } else {
                    Err("the mission has no cruise segment with a range".into())
                }
            }
            Requirement::Mach => cruises(p)
                .find_map(|(_, _, m, _)| m)
                .map(|m| (m, Quantity::Dimensionless))
                .ok_or_else(|| "no mission cruise segment is flown at a Mach number".into()),
            Requirement::Speed => cruises(p)
                .find_map(|(_, _, _, v)| v)
                .map(|v| (v, Quantity::Speed))
                .ok_or_else(|| "no mission cruise segment is flown at a speed".into()),
            Requirement::Payload => Ok((p.masses.payload.0, Quantity::Mass)),
            Requirement::TakeoffDistance => {
                first_constraint(p, |k| matches!(k, ConstraintKind::TakeoffRoll { .. }))
                    .ok_or_else(|| "the project has no takeoff_roll constraint".into())
            }
            Requirement::LandingDistance => {
                first_constraint(p, |k| matches!(k, ConstraintKind::LandingRoll { .. }))
                    .ok_or_else(|| "the project has no landing_roll constraint".into())
            }
            Requirement::Constraint(n) => {
                let c = p
                    .constraints
                    .iter()
                    .find(|c| &c.name == n)
                    .ok_or_else(|| format!("no constraint named '{n}'"))?;
                constraint_value(c).ok_or_else(|| {
                    format!("constraint '{n}' has no single value to vary (speed-defined cruise?)")
                })
            }
        }
    }

    /// A copy of `p` with this requirement set to `value` (SI).
    pub fn apply(&self, p: &Project, value: f64) -> Result<Project, String> {
        let mut q = p.clone();
        match self {
            Requirement::Range => {
                let (r0, _) = self.baseline(p)?;
                let k = value / r0;
                for s in &mut q.mission {
                    if let Segment::Cruise { range, .. } = s {
                        range.0 *= k;
                    }
                }
            }
            Requirement::Mach => {
                self.baseline(p)?;
                for s in &mut q.mission {
                    if let Segment::Cruise { mach, speed, .. } = s {
                        *mach = Some(value);
                        *speed = None;
                    }
                }
            }
            Requirement::Speed => {
                self.baseline(p)?;
                for s in &mut q.mission {
                    if let Segment::Cruise { mach, speed, .. } = s {
                        *mach = None;
                        *speed = Some(crate::units::Qty(value));
                    }
                }
            }
            Requirement::Payload => q.masses.payload.0 = value,
            Requirement::TakeoffDistance => {
                self.baseline(p)?;
                for c in &mut q.constraints {
                    if matches!(c.kind, ConstraintKind::TakeoffRoll { .. }) {
                        set_constraint_value(c, value);
                    }
                }
            }
            Requirement::LandingDistance => {
                self.baseline(p)?;
                for c in &mut q.constraints {
                    if matches!(c.kind, ConstraintKind::LandingRoll { .. }) {
                        set_constraint_value(c, value);
                    }
                }
            }
            Requirement::Constraint(n) => {
                self.baseline(p)?;
                if let Some(c) = q.constraints.iter_mut().find(|c| &c.name == n) {
                    set_constraint_value(c, value);
                }
            }
        }
        Ok(q)
    }

    /// Every requirement this project defines: the mission and payload ones, takeoff and landing
    /// distance, and each remaining named constraint with a value.
    pub fn defaults(p: &Project) -> Vec<Requirement> {
        let mut v = vec![Requirement::Range, Requirement::Mach, Requirement::Payload];
        v.extend([Requirement::TakeoffDistance, Requirement::LandingDistance]);
        for c in p.constraints.iter().filter(|c| c.enabled) {
            if !matches!(
                c.kind,
                ConstraintKind::TakeoffRoll { .. } | ConstraintKind::LandingRoll { .. }
            ) {
                v.push(Requirement::Constraint(c.name.clone()));
            }
        }
        v.retain(|r| r.baseline(p).is_ok_and(|(b, _)| b > 0.0));
        v
    }
}

/// `(name, range, mach, speed)` of each cruise segment.
fn cruises(p: &Project) -> impl Iterator<Item = (&str, f64, Option<f64>, Option<f64>)> {
    p.mission.iter().filter_map(|s| match s {
        Segment::Cruise {
            name,
            range,
            mach,
            speed,
            ..
        } => Some((name.as_str(), range.0, *mach, speed.map(|v| v.0))),
        _ => None,
    })
}

fn first_constraint(p: &Project, f: impl Fn(&ConstraintKind) -> bool) -> Option<(f64, Quantity)> {
    p.constraints
        .iter()
        .filter(|c| c.enabled && f(&c.kind))
        .find_map(constraint_value)
}

/// The main value of a constraint: distance, stall or climb speed, climb gradient, or Mach.
fn constraint_value(c: &Constraint) -> Option<(f64, Quantity)> {
    use ConstraintKind::*;
    match &c.kind {
        TakeoffRoll { distance, .. }
        | LandingRoll { distance, .. }
        | BalancedField { distance, .. } => Some((distance.0, Quantity::Length)),
        Stall { speed, .. } => Some((speed.0, Quantity::Speed)),
        Climb { rate, .. } => Some((rate.0, Quantity::Speed)),
        ClimbGradient { gradient, .. } => Some((*gradient, Quantity::Dimensionless)),
        Cruise { mach, .. } | Turn { mach, .. } | SpecificExcessPower { mach, .. } => {
            mach.map(|m| (m, Quantity::Dimensionless))
        }
    }
}

fn set_constraint_value(c: &mut Constraint, v: f64) {
    use ConstraintKind::*;
    match &mut c.kind {
        TakeoffRoll { distance, .. }
        | LandingRoll { distance, .. }
        | BalancedField { distance, .. } => distance.0 = v,
        Stall { speed, .. } => speed.0 = v,
        Climb { rate, .. } => rate.0 = v,
        ClimbGradient { gradient, .. } => *gradient = v,
        Cruise { mach, .. } | Turn { mach, .. } | SpecificExcessPower { mach, .. } => {
            *mach = Some(v)
        }
    }
}

/// Design metrics at one requirement value (SI: kg, m2, N or W, USD).
#[derive(Clone, Debug, Serialize)]
pub struct TradePoint {
    /// Requirement value (SI).
    pub value: f64,
    pub feasible: bool,
    /// Why the point is infeasible.
    pub note: Option<String>,
    pub w0: f64,
    pub fuel: f64,
    pub empty: f64,
    pub wing_area: f64,
    /// Sea-level static thrust (N) or power (W).
    pub installed: f64,
    /// Cost per aircraft (USD, DAPCA IV).
    pub cost: f64,
    /// Active constraint(s) at the design point.
    pub active: Vec<String>,
}

impl TradePoint {
    fn infeasible(value: f64, note: String) -> Self {
        TradePoint {
            value,
            feasible: false,
            note: Some(note),
            w0: f64::NAN,
            fuel: f64::NAN,
            empty: f64::NAN,
            wing_area: f64::NAN,
            installed: f64::NAN,
            cost: f64::NAN,
            active: Vec::new(),
        }
    }

    /// Metric by name: `w0`, `fuel`, `area`, `thrust`, `cost`.
    fn metrics(&self) -> [f64; 5] {
        [
            self.w0,
            self.fuel,
            self.wing_area,
            self.installed,
            self.cost,
        ]
    }
}

/// Re-solve `p` with `req` set to `value` (SI) and read the design back.
pub fn evaluate(p: &Project, req: &Requirement, value: f64) -> TradePoint {
    let q = match req.apply(p, value) {
        Ok(q) => q,
        Err(e) => return TradePoint::infeasible(value, e),
    };
    let s = solve(&q);
    let Some(d) = s.design else {
        return TradePoint::infeasible(
            value,
            "no feasible design: constraints and mission do not close".into(),
        );
    };
    let cost_in = q.cost_inputs().unwrap_or_default();
    let cost = crate::cost::estimate(
        &cost_in,
        d.sized.empty,
        crate::cost::max_speed_kmh(&q.constraints),
        crate::cost::max_mach(&q.constraints),
        d.installed,
        q.propulsion.is_propeller(),
    )
    .per_aircraft;
    if !(d.sized.w0.is_finite() && d.sized.w0 > 0.0) {
        return TradePoint::infeasible(value, "sizing did not converge".into());
    }
    TradePoint {
        value,
        feasible: true,
        note: None,
        w0: d.sized.w0,
        fuel: d.sized.fuel,
        empty: d.sized.empty,
        wing_area: d.wing_area,
        installed: d.installed,
        cost,
        active: d.active,
    }
}

/// A sweep of one requirement.
#[derive(Clone, Debug, Serialize)]
pub struct Sweep {
    pub requirement: String,
    pub key: String,
    pub quantity: Quantity,
    /// Baseline requirement value (SI).
    pub baseline_value: f64,
    pub baseline: TradePoint,
    pub points: Vec<TradePoint>,
    /// Marginal cost between consecutive points: change of `[w0, fuel, area, thrust, cost]` per
    /// natural unit step, or `None` when either neighbour is infeasible. Same length as `points`
    /// (the first entry is always `None`).
    pub marginal: Vec<Option<[f64; 5]>>,
    /// Natural unit step (SI) the marginals are quoted per.
    pub step: f64,
}

/// Sweep `req` from `lo` to `hi` (SI) in `n` (at least 2) equal steps, solving in parallel.
pub fn sweep(
    p: &Project,
    req: &Requirement,
    lo: f64,
    hi: f64,
    n: usize,
    units: UnitSystem,
) -> Result<Sweep, String> {
    if n < 2 {
        return Err("a sweep needs at least 2 points".into());
    }
    if !(lo.is_finite() && hi.is_finite()) || lo >= hi {
        return Err("the sweep needs lo < hi".into());
    }
    let (base, quantity) = req.baseline(p)?;
    let baseline = evaluate(p, req, base);
    let points: Vec<TradePoint> = (0..n)
        .into_par_iter()
        .map(|i| evaluate(p, req, lo + (hi - lo) * i as f64 / (n - 1) as f64))
        .collect();
    let step = quantity.step(units);
    let marginal = (0..n)
        .map(|i| {
            if i == 0 || !points[i].feasible || !points[i - 1].feasible {
                return None;
            }
            let dx = (points[i].value - points[i - 1].value) / step;
            let (a, b) = (points[i].metrics(), points[i - 1].metrics());
            Some(std::array::from_fn(|k| (a[k] - b[k]) / dx))
        })
        .collect();
    Ok(Sweep {
        requirement: req.label(),
        key: req.key(),
        quantity,
        baseline_value: base,
        baseline,
        points,
        marginal,
        step,
    })
}

/// Local sensitivity of the design to one requirement.
#[derive(Clone, Debug, Serialize)]
pub struct Sensitivity {
    pub requirement: String,
    pub key: String,
    pub quantity: Quantity,
    pub baseline_value: f64,
    pub baseline: TradePoint,
    pub low: TradePoint,
    pub high: TradePoint,
    /// Change of `[w0, fuel, area, thrust, cost]` per natural unit step, from the central (or
    /// one-sided, when one probe is infeasible) difference. `None` when both probes are infeasible.
    pub per_step: Option<[f64; 5]>,
    pub step: f64,
    /// `(dW0/W0) / (dx/x)`: percent change of takeoff weight per percent change of the requirement.
    pub elasticity: Option<f64>,
    /// 1 for the requirement with the largest `|elasticity|`.
    pub rank: usize,
}

/// Probe each requirement at `baseline * (1 -/+ frac)` and rank them by `|elasticity|` (largest
/// first; requirements that cannot be evaluated sort last).  Requirements the project does not
/// define are reported in the second return value.
pub fn sensitivity(
    p: &Project,
    reqs: &[Requirement],
    frac: f64,
    units: UnitSystem,
) -> (Vec<Sensitivity>, Vec<(Requirement, String)>) {
    let frac = frac.clamp(1e-4, 0.9);
    let mut skipped = Vec::new();
    let mut todo = Vec::new();
    for r in reqs {
        match r.baseline(p) {
            Ok((b, q)) if b != 0.0 => todo.push((r.clone(), b, q)),
            Ok(_) => skipped.push((r.clone(), "baseline is zero: no relative step".into())),
            Err(e) => skipped.push((r.clone(), e)),
        }
    }
    let base_cache = evaluate(p, &Requirement::Payload, p.masses.payload.0);
    let mut out: Vec<Sensitivity> = todo
        .par_iter()
        .map(|(r, b, q)| {
            let (xl, xh) = (b * (1.0 - frac), b * (1.0 + frac));
            let (low, high) = (evaluate(p, r, xl), evaluate(p, r, xh));
            let step = q.step(units);
            let (a, c, dx) = match (low.feasible, high.feasible) {
                (true, true) => (Some(high.metrics()), Some(low.metrics()), xh - xl),
                (true, false) => (Some(base_cache.metrics()), Some(low.metrics()), b - xl),
                (false, true) => (Some(high.metrics()), Some(base_cache.metrics()), xh - b),
                _ => (None, None, 1.0),
            };
            let per_step = match (a, c) {
                (Some(a), Some(c)) if base_cache.feasible || (low.feasible && high.feasible) => {
                    Some(std::array::from_fn(|k| (a[k] - c[k]) / dx * step))
                }
                _ => None,
            };
            let elasticity = per_step.map(|d| d[0] / step * b / base_cache.w0);
            Sensitivity {
                requirement: r.label(),
                key: r.key(),
                quantity: *q,
                baseline_value: *b,
                baseline: base_cache.clone(),
                low,
                high,
                per_step,
                step,
                elasticity,
                rank: 0,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        let ka = a.elasticity.map_or(f64::NEG_INFINITY, f64::abs);
        let kb = b.elasticity.map_or(f64::NEG_INFINITY, f64::abs);
        kb.total_cmp(&ka)
    });
    for (i, s) in out.iter_mut().enumerate() {
        s.rank = i + 1;
    }
    (out, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        let t = include_str!("../../../examples/fighter.toml");
        Project::from_toml(t).unwrap()
    }

    #[test]
    fn parse_requirements() {
        assert_eq!(Requirement::parse("range").unwrap(), Requirement::Range);
        assert_eq!(
            Requirement::parse("constraint:Stall 110 kt").unwrap(),
            Requirement::Constraint("Stall 110 kt".into())
        );
        assert!(Requirement::parse("nope").is_err());
    }

    #[test]
    fn parse_quantities() {
        let r = Quantity::Range;
        assert!((r.parse(UnitSystem::Imperial, "100").unwrap() - 185_200.0).abs() < 1e-6);
        assert!((r.parse(UnitSystem::Imperial, "100km").unwrap() - 100_000.0).abs() < 1e-6);
        assert!(
            (Quantity::Dimensionless
                .parse(UnitSystem::Si, "0.8")
                .unwrap()
                - 0.8)
                .abs()
                < 1e-12
        );
        assert!(Quantity::Dimensionless
            .parse(UnitSystem::Si, "0.8 kt")
            .is_err());
        assert!(r.parse(UnitSystem::Si, "abc").is_err());
    }

    #[test]
    fn more_range_costs_weight() {
        let p = fighter();
        let (b, _) = Requirement::Range.baseline(&p).unwrap();
        let s = sweep(
            &p,
            &Requirement::Range,
            0.6 * b,
            1.4 * b,
            5,
            UnitSystem::Imperial,
        )
        .unwrap();
        assert!(s.baseline.feasible);
        let w: Vec<f64> = s
            .points
            .iter()
            .filter(|x| x.feasible)
            .map(|x| x.w0)
            .collect();
        assert!(w.len() >= 2);
        assert!(w.windows(2).all(|a| a[1] > a[0]), "{w:?}");
        assert!(s.marginal.iter().flatten().all(|m| m[0] > 0.0));
    }

    #[test]
    fn absurd_range_is_flagged_not_fatal() {
        let p = fighter();
        let (b, _) = Requirement::Range.baseline(&p).unwrap();
        let s = sweep(&p, &Requirement::Range, b, 200.0 * b, 3, UnitSystem::Si).unwrap();
        let last = s.points.last().unwrap();
        assert!(!last.feasible && last.note.is_some());
    }

    #[test]
    fn ranking_orders_by_elasticity() {
        let p = fighter();
        let reqs = Requirement::defaults(&p);
        assert!(reqs.len() >= 4);
        let (r, _) = sensitivity(&p, &reqs, 0.1, UnitSystem::Imperial);
        let e: Vec<f64> = r
            .iter()
            .filter_map(|s| s.elasticity)
            .map(f64::abs)
            .collect();
        assert!(e.windows(2).all(|a| a[0] >= a[1]));
        assert_eq!(r[0].rank, 1);
        // Payload carries weight roughly proportionally.
        let pay = r.iter().find(|s| s.key == "payload").unwrap();
        assert!(pay.elasticity.unwrap() > 0.3);
    }

    #[test]
    fn missing_requirement_is_reported() {
        let mut p = fighter();
        p.constraints
            .retain(|c| !matches!(c.kind, ConstraintKind::LandingRoll { .. }));
        let (_, skipped) = sensitivity(&p, &[Requirement::LandingDistance], 0.1, UnitSystem::Si);
        assert_eq!(skipped.len(), 1);
    }
}
