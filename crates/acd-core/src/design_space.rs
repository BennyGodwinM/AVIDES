//! Design-space summary over the feasible (W/S, loading) candidates of a trade study.
//!
//! Report only. It reads the same candidate set as [`crate::pareto`] (every feasible grid cell
//! plus the constraint boundary, each closed with the weight sizing) and reports, for each
//! design variable (wing loading W/S and the thrust or power loading), the range explored and
//! where it sits at the optimum of each metric, and for each metric its best value with the
//! constraint(s) active there. A constraint is active when its requirement is within 0.5 % of
//! the required loading at that W/S (the rule `solve.rs` uses for the design point) or when W/S
//! sits within 0.5 % of a wing-loading ceiling. A candidate above the boundary (interior of
//! the feasible region) has no active thrust constraint.
//!
//! No equations and no book source: this is a summary of already-computed sizing data. The
//! grid is the project's `[sweep]`, so ranges are only as fine as that grid.

use crate::pareto::{Candidate, Metric};
use crate::solve::Solution;
use crate::units::{Dim, UnitSystem};
use serde::Serialize;

const ACTIVE_TOL: f64 = 0.995;

/// Best value of one metric and where it occurs (SI).
#[derive(Clone, Debug, Serialize)]
pub struct MetricOptimum {
    pub metric: Metric,
    pub best: f64,
    pub ws: f64,
    pub loading: f64,
    /// Constraints active at the optimum; empty when the point is interior.
    pub active: Vec<String>,
}

/// Range explored for one design variable (SI), and its value at each metric's optimum.
#[derive(Clone, Debug, Serialize)]
pub struct VariableRange {
    pub name: String,
    pub min: f64,
    pub max: f64,
    /// Number of distinct values among the candidates.
    pub distinct: usize,
    /// Value at the optimum of each metric, in the order of `DesignSpace::metrics`.
    pub at_best: Vec<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DesignSpace {
    pub axis_label: String,
    pub propeller: bool,
    pub candidates: usize,
    pub variables: Vec<VariableRange>,
    pub metrics: Vec<MetricOptimum>,
}

fn active_at(s: &Solution, c: &Candidate) -> Vec<String> {
    let mut out = Vec::new();
    if c.on_boundary {
        let near = s
            .curve
            .iter()
            .filter(|p| p.required.is_some())
            .min_by(|a, b| (a.ws - c.ws).abs().total_cmp(&(b.ws - c.ws).abs()));
        if let Some(p) = near {
            let req = c.loading;
            for (name, v) in s.constraint_names.iter().zip(&p.per_constraint) {
                if v.is_some_and(|v| v >= req * ACTIVE_TOL) {
                    out.push(name.clone());
                }
            }
        }
    }
    for (name, lim) in &s.wing_loading_limits {
        if c.ws >= lim * ACTIVE_TOL {
            out.push(name.clone());
        }
    }
    out
}

/// Summarise `cands` (from [`crate::pareto::candidates`]) over all metrics. `None` when empty.
pub fn summarize(s: &Solution, cands: &[Candidate], propeller: bool) -> Option<DesignSpace> {
    if cands.is_empty() {
        return None;
    }
    let metrics: Vec<MetricOptimum> = Metric::ALL
        .iter()
        .filter_map(|&m| {
            let c = cands.iter().min_by(|a, b| {
                a.metric(m)
                    .total_cmp(&b.metric(m))
                    .then(a.ws.total_cmp(&b.ws))
                    .then(a.loading.total_cmp(&b.loading))
            })?;
            Some(MetricOptimum {
                metric: m,
                best: c.metric(m),
                ws: c.ws,
                loading: c.loading,
                active: active_at(s, c),
            })
        })
        .collect();
    let var = |name: &str, f: fn(&Candidate) -> f64, pick: fn(&MetricOptimum) -> f64| {
        let mut v: Vec<f64> = cands.iter().map(f).collect();
        v.sort_by(f64::total_cmp);
        let (min, max) = (v[0], v[v.len() - 1]);
        v.dedup();
        VariableRange {
            name: name.to_string(),
            min,
            max,
            distinct: v.len(),
            at_best: metrics.iter().map(pick).collect(),
        }
    };
    let variables = vec![
        var("W/S", |c| c.ws, |m| m.ws),
        var(&s.axis_label, |c| c.loading, |m| m.loading),
    ];
    Some(DesignSpace {
        axis_label: s.axis_label.clone(),
        propeller,
        candidates: cands.len(),
        variables,
        metrics,
    })
}

fn num(v: f64) -> String {
    if v.abs() >= 100.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.3}")
    }
}

impl DesignSpace {
    fn var_text(&self, i: usize, u: UnitSystem, si: f64) -> String {
        if i == 0 {
            let (v, unit) = u.show(Dim::WingLoading, si);
            format!("{} {unit}", num(v))
        } else {
            format!("{si:.3}")
        }
    }

    fn metric_text(&self, u: UnitSystem, m: Metric, si: f64) -> String {
        let (v, unit) = m.display(u, self.propeller, si);
        format!("{} {unit}", num(v))
    }

    /// Per-variable table: header and rows (range explored, value at each metric's optimum).
    pub fn variable_table(&self, u: UnitSystem) -> (Vec<String>, Vec<Vec<String>>) {
        let mut head: Vec<String> = ["Variable", "Min", "Max", "Distinct"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        head.extend(
            self.metrics
                .iter()
                .map(|m| format!("At best {}", m.metric.label())),
        );
        let rows = self
            .variables
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let mut r = vec![
                    v.name.clone(),
                    self.var_text(i, u, v.min),
                    self.var_text(i, u, v.max),
                    v.distinct.to_string(),
                ];
                r.extend(v.at_best.iter().map(|&x| self.var_text(i, u, x)));
                r
            })
            .collect();
        (head, rows)
    }

    /// Per-metric table: best value and the constraint active at that optimum.
    pub fn metric_table(&self, u: UnitSystem) -> (Vec<String>, Vec<Vec<String>>) {
        let head = ["Metric", "Best", "Active constraint at the optimum"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let rows = self
            .metrics
            .iter()
            .map(|m| {
                vec![
                    m.metric.label().to_string(),
                    self.metric_text(u, m.metric, m.best),
                    if m.active.is_empty() {
                        "none (interior of the feasible region)".to_string()
                    } else {
                        m.active.join(", ")
                    },
                ]
            })
            .collect();
        (head, rows)
    }

    /// Plain-text block for the CLI.
    pub fn render(&self, u: UnitSystem) -> String {
        let mut s = format!("  {} feasible candidates\n", self.candidates);
        for (i, v) in self.variables.iter().enumerate() {
            s += &format!(
                "  {:<8} explored {} to {} ({} values)\n",
                v.name,
                self.var_text(i, u, v.min),
                self.var_text(i, u, v.max),
                v.distinct
            );
        }
        s += &format!(
            "\n  {:<24} {:>16} {:>14} {:>9}  active constraint\n",
            "metric (minimised)", "best", "W/S", self.axis_label
        );
        for m in &self.metrics {
            s += &format!(
                "  {:<24} {:>16} {:>14} {:>9.3}  {}\n",
                m.metric.label(),
                self.metric_text(u, m.metric, m.best),
                self.var_text(0, u, m.ws),
                m.loading,
                if m.active.is_empty() {
                    "none (interior)".to_string()
                } else {
                    m.active.join(", ")
                }
            );
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(ws: f64, loading: f64, w0: f64, on: bool) -> Candidate {
        Candidate {
            ws,
            loading,
            w0,
            empty: w0 * 0.5,
            fuel: w0 * 0.3,
            wing_area: w0 * 9.81 / ws,
            installed: loading * w0 * 9.81,
            cost: w0 * 1e3,
            on_boundary: on,
        }
    }

    fn sol() -> Solution {
        let p = crate::Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        crate::solve(&p)
    }

    #[test]
    fn ranges_and_optima() {
        let s = sol();
        let cands = vec![
            cand(2000.0, 0.8, 9000.0, true),
            cand(3000.0, 0.7, 8000.0, true),
            cand(3000.0, 0.9, 8500.0, false),
        ];
        let d = summarize(&s, &cands, false).unwrap();
        assert_eq!(d.candidates, 3);
        let ws = &d.variables[0];
        assert_eq!((ws.min, ws.max, ws.distinct), (2000.0, 3000.0, 2));
        let w0 = d.metrics.iter().find(|m| m.metric == Metric::TakeoffWeight);
        let w0 = w0.unwrap();
        assert_eq!((w0.best, w0.ws, w0.loading), (8000.0, 3000.0, 0.7));
        // the interior candidate never reports a thrust constraint
        let inner = active_at(&s, &cands[2]);
        assert!(inner.iter().all(|n| !s.constraint_names.contains(n)));
        assert!(summarize(&s, &[], false).is_none());
    }

    #[test]
    fn real_project_has_an_active_constraint_at_the_boundary() {
        let p = crate::Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let s = crate::solve(&p);
        let c = crate::pareto::candidates(&p, &s);
        let d = summarize(&s, &c, p.propulsion.is_propeller()).unwrap();
        assert!(d.metrics.iter().any(|m| !m.active.is_empty()));
        assert!(d.render(UnitSystem::Si).contains("feasible candidates"));
    }
}
