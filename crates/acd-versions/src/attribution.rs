//! "What caused this?": estimate how much of the result change each changed input is
//! responsible for.
//!
//! Every changed input (or, when there are many, every changed constraint or section) is replayed
//! on its own, in both directions:
//!
//! * forward: start from A and apply only this change, giving `f(A + c) - f(A)`;
//! * backward: start from B and undo only this change, giving `f(B) - f(B - c)`.
//!
//! The estimate is the mean of the two, which cancels the leading interaction term. The
//! contributions rarely sum exactly to `f(B) - f(A)` because inputs interact (a heavier payload
//! matters more at a higher drag); the difference is reported as the **interaction residual**
//! rather than hidden. A replay that makes the design infeasible has no number; it is flagged and
//! also falls into the residual.

use crate::diff::{apply_change, diff_trees, tree, Change, ChangeKind};
use crate::result::{MetricKind, METRICS};
use crate::summary::{summarize, ResultSummary};
use acd_core::Project;
use serde::{Deserialize, Serialize};

/// More units than this are merged by constraint or section to bound the number of solves.
pub const MAX_UNITS: usize = 24;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contribution {
    /// Readable name of the changed input (or group of inputs).
    pub label: String,
    pub group: String,
    /// Paths of the changes replayed together.
    pub paths: Vec<String>,
    /// Estimated share of the metric's change (SI units of the metric).
    pub value: Option<f64>,
    /// Forward replay alone, `f(A + c) - f(A)`.
    pub forward: Option<f64>,
    /// Backward replay alone, `f(B) - f(B - c)`.
    pub backward: Option<f64>,
    /// The replay made the design infeasible.
    pub infeasible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetricAttribution {
    pub key: String,
    pub label: String,
    pub kind: MetricKind,
    pub a: f64,
    pub b: f64,
    pub total: f64,
    pub contributions: Vec<Contribution>,
    /// `total - sum(contributions)`: interaction between inputs plus anything not attributable.
    pub residual: f64,
}

impl MetricAttribution {
    /// Contributions largest effect first.
    pub fn sorted(&self) -> Vec<&Contribution> {
        let mut v: Vec<&Contribution> = self.contributions.iter().collect();
        v.sort_by(|x, y| {
            y.value
                .unwrap_or(0.0)
                .abs()
                .total_cmp(&x.value.unwrap_or(0.0).abs())
        });
        v
    }
    pub fn explained(&self) -> f64 {
        self.contributions.iter().filter_map(|c| c.value).sum()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Attribution {
    pub metrics: Vec<MetricAttribution>,
    /// Number of changed inputs found.
    pub n_changes: usize,
    /// Inputs were merged by constraint or section because there were many.
    pub merged: bool,
    /// Why there is nothing to show (an endpoint is infeasible, or the inputs are identical).
    pub note: Option<String>,
}

impl Attribution {
    pub fn metric(&self, key: &str) -> Option<&MetricAttribution> {
        self.metrics.iter().find(|m| m.key == key)
    }
}

struct Unit {
    label: String,
    group: String,
    changes: Vec<usize>,
}

fn units(changes: &[Change]) -> (Vec<Unit>, bool) {
    let single = |i: usize, c: &Change| Unit {
        label: c.label(),
        group: c.group.clone(),
        changes: vec![i],
    };
    if changes.len() <= MAX_UNITS {
        return (
            changes
                .iter()
                .enumerate()
                .map(|(i, c)| single(i, c))
                .collect(),
            false,
        );
    }
    let merge = |key: &dyn Fn(&Change) -> (String, String)| {
        let mut out: Vec<(String, Unit)> = Vec::new();
        for (i, c) in changes.iter().enumerate() {
            let (k, label) = key(c);
            match out.iter_mut().find(|(kk, _)| *kk == k) {
                Some((_, u)) => u.changes.push(i),
                None => out.push((
                    k,
                    Unit {
                        label,
                        group: c.group.clone(),
                        changes: vec![i],
                    },
                )),
            }
        }
        out.into_iter().map(|(_, u)| u).collect::<Vec<_>>()
    };
    let by_entity = merge(&|c| {
        (
            format!("{}|{}", c.group, c.entity.clone().unwrap_or_default()),
            c.entity
                .clone()
                .unwrap_or_else(|| crate::diff::group_title(&c.group)),
        )
    });
    if by_entity.len() <= MAX_UNITS {
        return (by_entity, true);
    }
    (
        merge(&|c| (c.group.clone(), crate::diff::group_title(&c.group))),
        true,
    )
}

/// Sections that never influence the solved result.
fn inert(c: &Change) -> bool {
    matches!(c.group.as_str(), "name" | "units")
}

fn solve_tree(t: &toml::Value) -> Option<ResultSummary> {
    let p: Project = t.clone().try_into().ok()?;
    p.validate().ok()?;
    Some(summarize(&p))
}

/// Attribute the difference between `a` and `b`. `progress(done, total)` is called after each
/// replay; return `false` from it to cancel (the partial result is discarded).
pub fn attribute_with(
    a: &Project,
    b: &Project,
    sa: &ResultSummary,
    sb: &ResultSummary,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Option<Attribution> {
    let (ta, tb) = (tree(a), tree(b));
    let d = diff_trees(&ta, &tb);
    let mut out = Attribution {
        n_changes: d.changes.len(),
        ..Default::default()
    };
    if d.changes.is_empty() {
        out.note = Some("The inputs are identical.".into());
        return Some(out);
    }
    if !sa.feasible() || !sb.feasible() {
        out.note = Some(
            "One of the two designs is infeasible, so there is no result change to attribute."
                .into(),
        );
        return Some(out);
    }
    let (us, merged) = units(&d.changes);
    out.merged = merged;

    // metric -> contributions
    let mut per_metric: Vec<Vec<Contribution>> = vec![Vec::new(); METRICS.len()];
    let total_steps = us.len();
    for (n, u) in us.iter().enumerate() {
        let changes: Vec<&Change> = u.changes.iter().map(|&i| &d.changes[i]).collect();
        let paths: Vec<String> = changes.iter().map(|c| c.path.clone()).collect();
        let (fwd, bwd) = if changes.iter().all(|c| inert(c)) {
            (Some(sa.clone()), Some(sb.clone()))
        } else {
            let mut f = ta.clone();
            for c in &changes {
                apply_change(&mut f, &tb, c);
            }
            // Undo from B: apply the reverse change taken from A.
            let mut r = tb.clone();
            for c in &changes {
                let rev = Change {
                    kind: match c.kind {
                        ChangeKind::Added => ChangeKind::Removed,
                        ChangeKind::Removed => ChangeKind::Added,
                        k => k,
                    },
                    ..(*c).clone()
                };
                apply_change(&mut r, &ta, &rev);
            }
            (solve_tree(&f), solve_tree(&r))
        };
        for (mi, &(key, ..)) in METRICS.iter().enumerate() {
            let (fa, fb) = (sa.metric(key), sb.metric(key));
            let forward = fwd
                .as_ref()
                .and_then(|s| s.metric(key))
                .zip(fa)
                .map(|(x, y)| x - y);
            let backward = bwd
                .as_ref()
                .and_then(|s| s.metric(key))
                .zip(fb)
                .map(|(x, y)| y - x);
            let value = forward.zip(backward).map(|(f, r)| 0.5 * (f + r));
            per_metric[mi].push(Contribution {
                label: u.label.clone(),
                group: u.group.clone(),
                paths: paths.clone(),
                value,
                forward,
                backward,
                infeasible: fwd.is_none() || bwd.is_none(),
            });
        }
        if !progress(n + 1, total_steps) {
            return None;
        }
    }
    for (mi, &(key, label, kind, _)) in METRICS.iter().enumerate() {
        let (Some(x), Some(y)) = (sa.metric(key), sb.metric(key)) else {
            continue;
        };
        let contributions = std::mem::take(&mut per_metric[mi]);
        let explained: f64 = contributions.iter().filter_map(|c| c.value).sum();
        out.metrics.push(MetricAttribution {
            key: key.into(),
            label: label.into(),
            kind,
            a: x,
            b: y,
            total: y - x,
            contributions,
            residual: (y - x) - explained,
        });
    }
    Some(out)
}

/// [`attribute_with`] without progress or cancellation.
pub fn attribute(a: &Project, b: &Project, sa: &ResultSummary, sb: &ResultSummary) -> Attribution {
    attribute_with(a, b, sa, sb, &mut |_, _| true).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn single_change_is_fully_attributed() {
        let a = fighter();
        let mut b = a.clone();
        b.masses.payload.0 *= 1.3;
        let (sa, sb) = (summarize(&a), summarize(&b));
        let at = attribute(&a, &b, &sa, &sb);
        let m = at.metric("objective").unwrap();
        assert_eq!(m.contributions.len(), 1);
        assert!(m.total > 0.0);
        assert!(m.residual.abs() < 1e-9 * m.total.abs(), "{m:?}");
    }

    #[test]
    fn contributions_plus_residual_equal_total() {
        let a = fighter();
        let mut b = a.clone();
        b.masses.payload.0 *= 1.3;
        b.aero.cd0 = 0.026;
        b.masses.engine_specific = 7.0;
        let (sa, sb) = (summarize(&a), summarize(&b));
        let at = attribute(&a, &b, &sa, &sb);
        assert_eq!(at.n_changes, 3);
        for m in &at.metrics {
            let sum: f64 = m.contributions.iter().filter_map(|c| c.value).sum();
            assert!(
                (sum + m.residual - m.total).abs() <= 1e-9 * (1.0 + m.total.abs()),
                "{}",
                m.key
            );
        }
        let m = at.metric("objective").unwrap();
        // Interactions exist but are modest relative to the total for moderate changes.
        assert!(m.residual.abs() < 0.2 * m.total.abs(), "{m:?}");
        let top = m.sorted()[0];
        assert!(
            top.label.contains("payload") || top.label.contains("cd0"),
            "{}",
            top.label
        );
    }

    #[test]
    fn identical_and_infeasible_inputs_give_a_note() {
        let a = fighter();
        let s = summarize(&a);
        assert!(attribute(&a, &a, &s, &s).note.is_some());
        let mut bad = s.clone();
        bad.design = None;
        bad.objective = None;
        let mut b = a.clone();
        b.aero.cd0 = 0.03;
        assert!(attribute(&a, &b, &s, &bad).note.is_some());
    }

    #[test]
    fn cancel_returns_none() {
        let a = fighter();
        let mut b = a.clone();
        b.aero.cd0 = 0.03;
        let (sa, sb) = (summarize(&a), summarize(&b));
        assert!(attribute_with(&a, &b, &sa, &sb, &mut |_, _| false).is_none());
    }

    #[test]
    fn added_and_removed_constraints_are_replayed() {
        let a = fighter();
        let mut b = a.clone();
        let mut extra = b.constraints[0].clone();
        extra.name = "extra".into();
        b.constraints.push(extra);
        b.constraints.remove(1);
        let (sa, sb) = (summarize(&a), summarize(&b));
        let at = attribute(&a, &b, &sa, &sb);
        assert_eq!(at.n_changes, 2);
        assert!(at.metric("w0").is_some());
    }

    #[test]
    fn many_changes_are_merged() {
        let a = fighter();
        let mut b = a.clone();
        for c in &mut b.constraints {
            c.beta *= 0.99;
            c.cdr += 0.001;
            c.thrust_factor = 0.95;
            c.delta_isa = 3.0;
        }
        let (sa, sb) = (summarize(&a), summarize(&b));
        let at = attribute(&a, &b, &sa, &sb);
        assert!(at.n_changes > MAX_UNITS);
        assert!(at.merged);
        assert!(at.metric("objective").unwrap().contributions.len() <= MAX_UNITS);
    }
}
