//! Evaluating a project at its optimum (or at a fixed design point) and reading the metrics.

use acd_core::atmosphere::G0;
use acd_core::constraints::Limit;
use acd_core::methods::{boundary, evaluate as eval_limit, max_wing_loading};
use acd_core::sizing::size_with;
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use serde::Serialize;

/// A computed metric of a sized design.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Out {
    /// Takeoff mass (kg).
    W0,
    /// Empty mass (kg).
    Empty,
    /// Fuel mass (kg).
    Fuel,
    /// Wing area (m2).
    WingArea,
    /// Sea-level static thrust (N) or power (W).
    Installed,
    /// Takeoff wing loading (N/m2).
    WingLoading,
    /// T/W, or P/W (W/N) for propeller aircraft.
    Loading,
    /// Cost per aircraft (USD, DAPCA IV).
    Cost,
    /// L/D of the mission segment that burns the most fuel.
    CruiseLd,
    /// Mission fuel fraction including reserves.
    FuelFraction,
}

impl Out {
    pub const ALL: [Out; 10] = [
        Out::W0,
        Out::Empty,
        Out::Fuel,
        Out::WingArea,
        Out::Installed,
        Out::WingLoading,
        Out::Loading,
        Out::Cost,
        Out::CruiseLd,
        Out::FuelFraction,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Out::W0 => "takeoff mass",
            Out::Empty => "empty mass",
            Out::Fuel => "fuel mass",
            Out::WingArea => "wing area",
            Out::Installed => "installed thrust/power",
            Out::WingLoading => "W/S",
            Out::Loading => "T/W (P/W)",
            Out::Cost => "cost per aircraft",
            Out::CruiseLd => "cruise L/D",
            Out::FuelFraction => "fuel fraction",
        }
    }

    /// Stable token for CLI flags and file headers.
    pub fn key(self) -> &'static str {
        match self {
            Out::W0 => "w0",
            Out::Empty => "empty",
            Out::Fuel => "fuel",
            Out::WingArea => "area",
            Out::Installed => "installed",
            Out::WingLoading => "ws",
            Out::Loading => "loading",
            Out::Cost => "cost",
            Out::CruiseLd => "ld",
            Out::FuelFraction => "fuel_fraction",
        }
    }

    pub fn parse(s: &str) -> Option<Out> {
        let s = s.trim().to_ascii_lowercase();
        Out::ALL
            .into_iter()
            .find(|o| o.key() == s)
            .or(match s.as_str() {
                "mtow" | "takeoff" | "tow" => Some(Out::W0),
                "we" => Some(Out::Empty),
                "wf" => Some(Out::Fuel),
                "s" | "wing_area" => Some(Out::WingArea),
                "thrust" | "power" | "t" | "p" => Some(Out::Installed),
                "w/s" | "wing_loading" => Some(Out::WingLoading),
                "tw" | "t/w" | "pw" | "p/w" => Some(Out::Loading),
                "usd" | "price" => Some(Out::Cost),
                "l/d" | "cruise_ld" => Some(Out::CruiseLd),
                _ => None,
            })
    }

    /// Whether a larger value is worse for a designer (used to colour deltas); `None` is neutral.
    pub fn lower_is_better(self) -> bool {
        !matches!(self, Out::CruiseLd)
    }

    /// Convert an SI value for display, returning `(value, unit)`.
    pub fn display(self, u: UnitSystem, propeller: bool, si: f64) -> (f64, &'static str) {
        match self {
            Out::W0 | Out::Empty | Out::Fuel => u.show(Dim::Mass, si),
            Out::WingArea => u.show(Dim::Area, si),
            Out::Installed if propeller => match u {
                UnitSystem::Si => (si / 1000.0, "kW"),
                UnitSystem::Imperial => (si / 745.699_872, "hp"),
            },
            Out::Installed => u.show(Dim::Force, si),
            Out::WingLoading => u.show(Dim::WingLoading, si),
            Out::Loading if propeller => match u {
                UnitSystem::Si => (si, "W/N"),
                UnitSystem::Imperial => (si * 745.699_872_f64.recip() * 4.448_221_615, "hp/lbf"),
            },
            Out::Loading => (si, ""),
            Out::Cost => (si / 1.0e6, "M USD"),
            Out::CruiseLd => (si, ""),
            Out::FuelFraction => (si, ""),
        }
    }
}

/// Everything read off one sized design (SI).
#[derive(Clone, Debug, Serialize)]
pub struct Outputs {
    pub w0: f64,
    pub empty: f64,
    pub fuel: f64,
    pub wing_area: f64,
    pub installed: f64,
    pub ws: f64,
    pub loading: f64,
    pub cost: f64,
    pub cruise_ld: f64,
    pub fuel_fraction: f64,
    /// False when a fixed design point misses a constraint (see `violated`).
    pub feasible: bool,
    /// Constraints that set the design point.
    pub active: Vec<String>,
    /// Constraints a fixed design point fails.
    pub violated: Vec<String>,
}

impl Outputs {
    pub fn get(&self, o: Out) -> f64 {
        match o {
            Out::W0 => self.w0,
            Out::Empty => self.empty,
            Out::Fuel => self.fuel,
            Out::WingArea => self.wing_area,
            Out::Installed => self.installed,
            Out::WingLoading => self.ws,
            Out::Loading => self.loading,
            Out::Cost => self.cost,
            Out::CruiseLd => self.cruise_ld,
            Out::FuelFraction => self.fuel_fraction,
        }
    }
}

/// How the design point is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum DesignMode {
    /// Re-optimise: the minimum-objective point on the constraint boundary.
    #[default]
    Optimum,
    /// Pin W/S and/or T/W (P/W). A missing one is taken from the constraint boundary (T/W) or
    /// scanned for the lightest feasible aircraft (W/S).
    Fixed {
        ws: Option<f64>,
        loading: Option<f64>,
    },
}

fn reference_ld(segs: &[acd_core::mission::SegmentResult]) -> f64 {
    segs.iter()
        .filter(|s| s.l_over_d.is_some())
        .min_by(|a, b| a.fraction.total_cmp(&b.fraction))
        .and_then(|s| s.l_over_d)
        .unwrap_or(f64::NAN)
}

fn outputs_from(p: &Project, sized: &acd_core::sizing::Sized, ws: f64, loading: f64) -> Outputs {
    let w_n = sized.w0 * G0;
    let cost_in = p.cost_inputs().unwrap_or_default();
    let cost = acd_core::cost::estimate(
        &cost_in,
        sized.empty,
        acd_core::cost::max_speed_kmh(&p.constraints),
        acd_core::cost::max_mach(&p.constraints),
        loading * w_n,
        p.propulsion.is_propeller(),
    )
    .per_aircraft;
    Outputs {
        w0: sized.w0,
        empty: sized.empty,
        fuel: sized.fuel,
        wing_area: w_n / ws,
        installed: loading * w_n,
        ws,
        loading,
        cost,
        cruise_ld: reference_ld(&sized.mission.segments),
        fuel_fraction: sized.mission.fuel_fraction,
        feasible: true,
        active: Vec::new(),
        violated: Vec::new(),
    }
}

/// Size the project under `mode`. `None` when no feasible or closed design exists.
pub fn evaluate(p: &Project, mode: DesignMode) -> Option<Outputs> {
    match mode {
        DesignMode::Optimum => {
            // The surface is not needed here; the smallest grid keeps each solve cheap.
            let mut q = p.clone();
            q.sweep.n_loading = 5;
            let s = acd_core::solve_live(&q);
            let d = s.design?;
            let mut o = outputs_from(p, &d.sized, d.ws, d.loading);
            o.active = d.active;
            Some(o)
        }
        DesignMode::Fixed { ws, loading } => eval_fixed(p, ws, loading),
    }
}

fn eval_fixed(p: &Project, ws: Option<f64>, loading: Option<f64>) -> Option<Outputs> {
    let res = p.resolve();
    let (aero, cons, lay) = (&res.aero, &res.constraints, &res.layout);
    let method = p.method;
    let (cap, _) = max_wing_loading(method, cons, aero, &p.propulsion);
    let bound = |w: f64| lay.apply_floor(boundary(method, cons, aero, &p.propulsion, w));
    let size = |w: f64, l: f64| size_with(&p.masses, &p.weight_model, lay, &p.mission, aero, w, l);
    let ws = match (ws, loading) {
        (Some(w), _) => w,
        (None, None) => return None,
        (None, Some(l)) => {
            // Lightest aircraft over the sweep range at the pinned loading.
            let n = p.sweep.n_ws.clamp(5, 200);
            let (a, b) = (p.sweep.ws_min.0, p.sweep.ws_max.0.min(cap));
            let mut best: Option<(f64, f64)> = None;
            for i in 0..n {
                let w = a + (b - a) * i as f64 / (n - 1) as f64;
                if bound(w).required.is_some_and(|r| l >= r) {
                    if let Some(s) = size(w, l) {
                        let v = s.objective(p.objective);
                        if best.is_none_or(|(_, bv)| v < bv) {
                            best = Some((w, v));
                        }
                    }
                }
            }
            best.map(|(w, _)| w)?
        }
    };
    let b = bound(ws);
    let loading = loading.or(b.required)?;
    let sized = size(ws, loading)?;
    let mut o = outputs_from(p, &sized, ws, loading);
    for (n, v) in &b.per_constraint {
        if v.is_some_and(|v| v > loading * (1.0 + 1e-9)) {
            o.violated.push(n.clone());
        }
        if v.is_some_and(|v| (v - loading).abs() <= 0.005 * loading) {
            o.active.push(n.clone());
        }
    }
    if b.required.is_none() {
        o.violated.push(
            b.driver
                .clone()
                .unwrap_or_else(|| "constraint boundary".into()),
        );
    }
    for c in cons.iter().filter(|c| c.is_wing_loading_limit()) {
        if let Limit::MaxWingLoading(w) = eval_limit(method, c, aero, &p.propulsion, 1.0) {
            if ws > w * (1.0 + 1e-9) {
                o.violated.push(c.name.clone());
            }
        }
    }
    o.feasible = o.violated.is_empty();
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn optimum_matches_solve() {
        let p = fighter();
        let s = acd_core::solve::solve(&p);
        let d = s.design.unwrap();
        let o = evaluate(&p, DesignMode::Optimum).unwrap();
        assert!((o.w0 - d.sized.w0).abs() < 1e-9 * d.sized.w0);
        assert!((o.wing_area - d.wing_area).abs() < 1e-9 * d.wing_area);
        assert!(o.cost > 0.0 && o.cruise_ld.is_finite());
    }

    #[test]
    fn fixed_point_at_optimum_reproduces_it() {
        let p = fighter();
        let o = evaluate(&p, DesignMode::Optimum).unwrap();
        let f = evaluate(
            &p,
            DesignMode::Fixed {
                ws: Some(o.ws),
                loading: Some(o.loading * 1.0000001),
            },
        )
        .unwrap();
        assert!(f.feasible, "violated: {:?}", f.violated);
        assert!((f.w0 - o.w0).abs() < 1e-5 * o.w0);
        // Starving the engine violates a constraint.
        let g = evaluate(
            &p,
            DesignMode::Fixed {
                ws: Some(o.ws),
                loading: Some(o.loading * 0.8),
            },
        )
        .unwrap();
        assert!(!g.feasible && !g.violated.is_empty());
    }
}
