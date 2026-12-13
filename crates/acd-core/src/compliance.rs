//! Compliance matrix: every enabled requirement (constraint) traced to its source and checked
//! against the design point the solver chose, with the margin and a pass/fail status.

use crate::project::Project;
use crate::requirements::trace;
use crate::solve::Solution;
use serde::Serialize;

/// Which quantity a row compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Quantity {
    /// Required thrust or power loading (T/W or P/W) against the design's installed loading.
    Loading,
    /// Wing loading ceiling (N/m2) against the design's W/S.
    WingLoading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Status {
    /// Met with margin.
    Pass,
    /// Met with (almost) no margin: this requirement sizes the design.
    Active,
    Fail,
    /// No feasible design point, so nothing to check against.
    NoDesign,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Active => "pass (sizing)",
            Status::Fail => "FAIL",
            Status::NoDesign => "no design",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ComplianceRow {
    pub constraint: String,
    pub kind: String,
    pub requirement: String,
    pub source: String,
    pub basis: String,
    pub quantity: Quantity,
    /// Value the requirement demands at the design wing loading (loading, or W/S ceiling).
    pub required: Option<f64>,
    /// Value the design provides (installed loading, or the design W/S).
    pub provided: Option<f64>,
    /// Fractional margin, positive when the design exceeds the requirement.
    pub margin: Option<f64>,
    pub status: Status,
}

/// Margin below which a met requirement counts as the one sizing the design.
pub const ACTIVE_BAND: f64 = 0.005;

fn judge(margin: f64) -> Status {
    if margin < -1e-6 {
        Status::Fail
    } else if margin <= ACTIVE_BAND {
        Status::Active
    } else {
        Status::Pass
    }
}

/// Build the matrix for a solved project: thrust/power constraints first (in project order),
/// then wing-loading ceilings.
pub fn matrix(p: &Project, s: &Solution) -> Vec<ComplianceRow> {
    let tr = trace(p);
    let meta = |name: &str| match tr.iter().find(|t| t.constraint == name) {
        Some(t) => (
            t.kind.to_string(),
            t.requirement.clone(),
            t.source.clone(),
            t.basis.to_string(),
        ),
        None => (
            "layout".into(),
            String::new(),
            "layout-derived".into(),
            "derived".into(),
        ),
    };
    let mut out = Vec::new();
    let d = s.design.as_ref();
    let thrust: Vec<(String, Option<f64>)> = match d {
        Some(d) => d.per_constraint.clone(),
        None => s
            .constraint_names
            .iter()
            .map(|n| (n.clone(), None))
            .collect(),
    };
    for (name, req) in thrust {
        let (kind, requirement, source, basis) = meta(&name);
        let provided = d.map(|d| d.loading);
        let margin = match (req, provided) {
            (Some(r), Some(v)) if r > 0.0 => Some(v / r - 1.0),
            _ => None,
        };
        out.push(ComplianceRow {
            constraint: name,
            kind,
            requirement,
            source,
            basis,
            quantity: Quantity::Loading,
            required: req,
            provided,
            margin,
            status: match (d, margin) {
                (None, _) => Status::NoDesign,
                (_, Some(m)) => judge(m),
                // No solution at the design W/S: the requirement cannot be met there.
                (_, None) => Status::Fail,
            },
        });
    }
    for (name, limit) in &s.wing_loading_limits {
        let (kind, requirement, source, basis) = meta(name);
        let provided = d.map(|d| d.ws);
        let margin = provided.filter(|w| *w > 0.0).map(|w| limit / w - 1.0);
        out.push(ComplianceRow {
            constraint: name.clone(),
            kind,
            requirement,
            source,
            basis,
            quantity: Quantity::WingLoading,
            required: Some(*limit),
            provided,
            margin,
            status: margin.map(judge).unwrap_or(Status::NoDesign),
        });
    }
    out
}

/// Order rows tightest first: lowest margin (failures, then sizing rows) at the top, rows without
/// a margin last. The sort is stable, so ties keep project order.
pub fn sort_by_margin(rows: &mut [ComplianceRow]) {
    rows.sort_by(|a, b| match (a.margin, b.margin) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
}

/// The basis values a row can carry, for the "by source" filter.
pub const BASES: [&str; 4] = ["spec", "regulation", "program", "user"];

/// (met, total) over the rows that could be checked.
pub fn tally(rows: &[ComplianceRow]) -> (usize, usize) {
    let checked: Vec<_> = rows
        .iter()
        .filter(|r| r.status != Status::NoDesign)
        .collect();
    (
        checked.iter().filter(|r| r.status != Status::Fail).count(),
        checked.len(),
    )
}

/// Margin as text such as "+12.3%".
pub fn margin_text(m: Option<f64>) -> String {
    m.map(|m| format!("{:+.1}%", m * 100.0))
        .unwrap_or_else(|| "-".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_passes_at_the_solved_design_and_flags_active_rows() {
        let mut p = crate::library::instantiate_by_id("transport", &Default::default()).unwrap();
        crate::requirements::apply_mil3013(&mut p, "transport").unwrap();
        let s = crate::solve::solve(&p);
        let rows = matrix(&p, &s);
        assert!(!rows.is_empty());
        let (met, total) = tally(&rows);
        assert_eq!(met, total, "{rows:#?}");
        assert!(rows.iter().any(|r| r.status == Status::Active));
        assert!(rows.iter().any(|r| r.quantity == Quantity::WingLoading));
    }

    #[test]
    fn sort_by_margin_puts_the_tightest_first() {
        let p = crate::library::instantiate_by_id("fighter", &Default::default()).unwrap();
        let s = crate::solve::solve(&p);
        let mut rows = matrix(&p, &s);
        sort_by_margin(&mut rows);
        let m: Vec<f64> = rows.iter().filter_map(|r| r.margin).collect();
        assert!(m.windows(2).all(|w| w[0] <= w[1]), "{m:?}");
        let first_none = rows.iter().position(|r| r.margin.is_none());
        if let Some(i) = first_none {
            assert!(rows[i..].iter().all(|r| r.margin.is_none()));
        }
    }

    #[test]
    fn a_tight_loading_fails() {
        let p = crate::library::instantiate_by_id("fighter", &Default::default()).unwrap();
        let mut s = crate::solve::solve(&p);
        s.design.as_mut().unwrap().loading *= 0.5;
        let rows = matrix(&p, &s);
        assert!(rows.iter().any(|r| r.status == Status::Fail));
    }
}
