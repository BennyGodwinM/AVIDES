//! A compact, serialisable record of a solved design, stored with every snapshot so that
//! comparing two versions needs no re-solve.

use acd_core::Project;
use serde::{Deserialize, Serialize};

const LB: f64 = 0.453_592_37;

/// One constraint's standing at the design point.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Margin {
    pub name: String,
    /// `thrust` (required T/W or P/W, margin against the design loading) or `wing_loading`
    /// (ceiling in N/m2, margin against the design W/S).
    pub kind: String,
    /// Required loading, or the wing-loading ceiling (N/m2).
    pub value: Option<f64>,
    /// Fractional headroom: `(available - required) / available`. `None` when the constraint
    /// cannot be met at all.
    pub margin: Option<f64>,
    /// Within 0.5 % of the binding requirement.
    pub active: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DesignSummary {
    pub w0: f64,
    pub empty: f64,
    pub fuel: f64,
    pub payload: f64,
    pub wing: f64,
    pub engine: f64,
    pub fixed: f64,
    pub lift_system: f64,
    pub fuel_fraction: f64,
    /// Design wing loading (N/m2).
    pub ws: f64,
    /// Design thrust or power loading (T/W, or P/W in W/N).
    pub loading: f64,
    /// Takeoff wing area (m2).
    pub wing_area: f64,
    /// Sea-level static thrust (N) or power (W).
    pub installed: f64,
    /// Cruise range of the primary mission, m.
    #[serde(default)]
    pub range: Option<f64>,
    /// Cost per aircraft, USD (Raymer DAPCA IV).
    #[serde(default)]
    pub unit_cost: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ResultSummary {
    pub project_name: String,
    pub method: String,
    pub objective_label: String,
    /// Value of the objective at the design point (kg), `None` when infeasible.
    pub objective: Option<f64>,
    pub propeller: bool,
    pub design: Option<DesignSummary>,
    pub margins: Vec<Margin>,
    /// Constraints that bind at the design point.
    pub active: Vec<String>,
    /// Tier 2 component buildup, kg.
    pub components: Vec<(String, f64)>,
}

impl ResultSummary {
    pub fn feasible(&self) -> bool {
        self.design.is_some()
    }

    /// Named scalar for comparison and attribution (SI: kg, N/m2, m2, N or W).
    pub fn metric(&self, key: &str) -> Option<f64> {
        if key == "objective" {
            return self.objective;
        }
        let d = self.design.as_ref()?;
        Some(match key {
            "w0" => d.w0,
            "empty" => d.empty,
            "fuel" => d.fuel,
            "payload" => d.payload,
            "wing" => d.wing,
            "engine" => d.engine,
            "fixed" => d.fixed,
            "lift_system" => d.lift_system,
            "fuel_fraction" => d.fuel_fraction,
            "ws" => d.ws,
            "loading" => d.loading,
            "wing_area" => d.wing_area,
            "installed" => d.installed,
            "range" => d.range?,
            "unit_cost" => d.unit_cost?,
            _ => return None,
        })
    }
}

fn cruise_range(p: &Project) -> Option<f64> {
    let r: f64 = p
        .mission
        .iter()
        .filter_map(|s| match s {
            acd_core::mission::Segment::Cruise { range, .. } => Some(range.0),
            _ => None,
        })
        .sum();
    (r > 0.0).then_some(r)
}

/// The same cost estimate as the trade study (`pareto.rs`).
fn unit_cost(p: &Project, empty: f64, installed: f64) -> Option<f64> {
    let inputs = p.cost_inputs().ok()?;
    let c = acd_core::cost::estimate(
        &inputs,
        empty,
        acd_core::cost::max_speed_kmh(&p.constraints),
        acd_core::cost::max_mach(&p.constraints),
        installed,
        p.propulsion.is_propeller(),
    );
    Some(c.per_aircraft).filter(|x| x.is_finite() && *x > 0.0)
}

/// Solve `p` and record the result. A reduced surface grid keeps this fast; the design point
/// depends only on the boundary curve, so the numbers equal those of a full solve.
pub fn summarize(p: &Project) -> ResultSummary {
    let mut q = p.clone();
    q.sweep.n_loading = 5;
    let s = acd_core::solve_live(&q);
    let mut margins = Vec::new();
    let mut active = Vec::new();
    let design = s.design.as_ref().map(|d| {
        let sz = &d.sized;
        for (name, req) in &d.per_constraint {
            margins.push(Margin {
                name: name.clone(),
                kind: "thrust".into(),
                value: *req,
                margin: req.map(|r| (d.loading - r) / d.loading),
                active: req.is_some_and(|r| r >= d.loading * 0.995),
            });
        }
        for (name, lim) in &s.wing_loading_limits {
            margins.push(Margin {
                name: name.clone(),
                kind: "wing_loading".into(),
                value: Some(*lim),
                margin: Some((lim - d.ws) / lim),
                active: *lim <= d.ws * 1.005,
            });
        }
        active = d.active.clone();
        DesignSummary {
            w0: sz.w0,
            empty: sz.empty,
            fuel: sz.fuel,
            payload: sz.payload,
            wing: sz.wing,
            engine: sz.engine,
            fixed: sz.fixed,
            lift_system: sz.lift_system,
            fuel_fraction: sz.mission.fuel_fraction,
            ws: d.ws,
            loading: d.loading,
            wing_area: d.wing_area,
            installed: d.installed,
            range: cruise_range(p),
            unit_cost: unit_cost(p, sz.empty, d.installed),
        }
    });
    let components = s
        .component_weights
        .as_ref()
        .map(|b| {
            b.components
                .iter()
                .map(|c| (c.name.clone(), c.lb * LB))
                .collect()
        })
        .unwrap_or_default();
    ResultSummary {
        project_name: p.name.clone(),
        method: format!("{:?}", p.method).to_lowercase(),
        objective_label: s.objective_label.clone(),
        objective: s.design.as_ref().map(|d| d.objective),
        propeller: p.propulsion.is_propeller(),
        design,
        margins,
        active,
        components,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn summary_matches_full_solve() {
        let p = fighter();
        let sm = summarize(&p);
        let full = acd_core::solve::solve(&p);
        let d = full.design.unwrap();
        assert!(sm.feasible());
        assert_eq!(sm.objective, Some(d.objective));
        assert_eq!(sm.design.as_ref().unwrap().ws, d.ws);
        assert!(!sm.margins.is_empty());
        assert!(sm.margins.iter().any(|m| m.active));
        for m in sm.margins.iter().filter(|m| m.kind == "thrust") {
            assert!(m.margin.is_none_or(|x| x >= -1e-9), "{m:?}");
        }
    }

    #[test]
    fn summary_roundtrips_through_json() {
        let sm = summarize(&fighter());
        let j = serde_json::to_string(&sm).unwrap();
        assert_eq!(serde_json::from_str::<ResultSummary>(&j).unwrap(), sm);
    }
}
