//! Difference between two solved designs.

use crate::diff::format_sig;
use crate::summary::ResultSummary;
use acd_core::units::{Dim, UnitSystem};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricKind {
    Mass,
    WingLoading,
    Area,
    /// Thrust (N) for jets, power (W) for propellers.
    Installed,
    /// Dimensionless (T/W, fuel fraction).
    Ratio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Better {
    Lower,
    Higher,
    Neutral,
}

/// Key, label, kind and which direction is an improvement.
pub const METRICS: &[(&str, &str, MetricKind, Better)] = &[
    ("objective", "Objective", MetricKind::Mass, Better::Lower),
    ("w0", "Takeoff mass", MetricKind::Mass, Better::Lower),
    ("empty", "Empty mass", MetricKind::Mass, Better::Lower),
    ("fuel", "Fuel mass", MetricKind::Mass, Better::Lower),
    ("payload", "Payload", MetricKind::Mass, Better::Neutral),
    ("wing", "Wing mass", MetricKind::Mass, Better::Lower),
    ("engine", "Engine mass", MetricKind::Mass, Better::Lower),
    ("fixed", "Fixed mass", MetricKind::Mass, Better::Lower),
    (
        "lift_system",
        "Lift-system mass",
        MetricKind::Mass,
        Better::Lower,
    ),
    (
        "fuel_fraction",
        "Fuel fraction",
        MetricKind::Ratio,
        Better::Lower,
    ),
    (
        "ws",
        "Wing loading W/S",
        MetricKind::WingLoading,
        Better::Neutral,
    ),
    (
        "loading",
        "T/W (or P/W)",
        MetricKind::Ratio,
        Better::Neutral,
    ),
    ("wing_area", "Wing area", MetricKind::Area, Better::Lower),
    (
        "installed",
        "Installed thrust or power",
        MetricKind::Installed,
        Better::Lower,
    ),
];

/// Format an SI value of `kind` for display.
pub fn format_metric(kind: MetricKind, v: f64, sys: UnitSystem, propeller: bool) -> String {
    let with = |d: Dim| {
        let (x, u) = sys.show(d, v);
        format!("{} {u}", format_sig(x))
    };
    match kind {
        MetricKind::Mass => with(Dim::Mass),
        MetricKind::WingLoading => with(Dim::WingLoading),
        MetricKind::Area => with(Dim::Area),
        MetricKind::Installed if propeller => match sys {
            UnitSystem::Si => format!("{} kW", format_sig(v / 1000.0)),
            UnitSystem::Imperial => format!("{} hp", format_sig(v / 745.699_871_582)),
        },
        MetricKind::Installed => with(Dim::Force),
        MetricKind::Ratio => format_sig(v),
    }
}

/// Format a *difference* (no offset conversion needed for these linear units).
pub fn format_delta(kind: MetricKind, d: f64, sys: UnitSystem, propeller: bool) -> String {
    let s = format_metric(kind, d.abs(), sys, propeller);
    format!("{}{s}", if d < 0.0 { "-" } else { "+" })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetricDelta {
    pub key: String,
    pub label: String,
    pub kind: MetricKind,
    pub better: Better,
    pub a: Option<f64>,
    pub b: Option<f64>,
    pub delta: Option<f64>,
    pub pct: Option<f64>,
}

impl MetricDelta {
    /// `Some(true)` when the change is an improvement, `Some(false)` when it is worse.
    pub fn improved(&self) -> Option<bool> {
        let d = self.delta?;
        if d.abs() < 1e-12 * self.a.unwrap_or(1.0).abs().max(1.0) {
            return None;
        }
        match self.better {
            Better::Lower => Some(d < 0.0),
            Better::Higher => Some(d > 0.0),
            Better::Neutral => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    Both,
    OnlyA,
    OnlyB,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarginDelta {
    pub name: String,
    pub kind: String,
    pub presence: Presence,
    pub a: Option<f64>,
    pub b: Option<f64>,
    /// Change in margin, fractional (0.05 = five points of headroom).
    pub delta: Option<f64>,
    pub a_active: bool,
    pub b_active: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DriverChange {
    pub name: String,
    pub was_active: bool,
    pub now_active: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComponentDelta {
    pub name: String,
    pub presence: Presence,
    pub a: Option<f64>,
    pub b: Option<f64>,
    pub delta: f64,
    pub pct: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultDiff {
    pub feasible_a: bool,
    pub feasible_b: bool,
    pub propeller: bool,
    pub method_change: Option<(String, String)>,
    pub objective_label: (String, String),
    pub metrics: Vec<MetricDelta>,
    pub margins: Vec<MarginDelta>,
    pub drivers: Vec<DriverChange>,
    pub components: Vec<ComponentDelta>,
}

impl ResultDiff {
    pub fn metric(&self, key: &str) -> Option<&MetricDelta> {
        self.metrics.iter().find(|m| m.key == key)
    }
    /// Nothing differs.
    pub fn is_empty(&self) -> bool {
        self.method_change.is_none()
            && self.feasible_a == self.feasible_b
            && self
                .metrics
                .iter()
                .all(|m| m.delta.is_none_or(|d| d == 0.0))
            && self
                .margins
                .iter()
                .all(|m| m.delta.is_none_or(|d| d == 0.0) && m.presence == Presence::Both)
            && self.drivers.is_empty()
            && self.components.iter().all(|c| c.delta == 0.0)
    }
}

fn pct(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(x), Some(y)) if x != 0.0 => Some((y - x) / x.abs() * 100.0),
        _ => None,
    }
}

/// Compare two result summaries (no solving).
pub fn diff_results(a: &ResultSummary, b: &ResultSummary) -> ResultDiff {
    let metrics = METRICS
        .iter()
        .map(|&(key, label, kind, better)| {
            let (x, y) = (a.metric(key), b.metric(key));
            MetricDelta {
                key: key.into(),
                label: label.into(),
                kind,
                better,
                a: x,
                b: y,
                delta: x.zip(y).map(|(p, q)| q - p),
                pct: pct(x, y),
            }
        })
        .collect();

    let mut margins = Vec::new();
    let mut seen = Vec::new();
    for m in &a.margins {
        let other = b
            .margins
            .iter()
            .find(|n| n.name == m.name && n.kind == m.kind);
        seen.push((m.name.clone(), m.kind.clone()));
        margins.push(MarginDelta {
            name: m.name.clone(),
            kind: m.kind.clone(),
            presence: if other.is_some() {
                Presence::Both
            } else {
                Presence::OnlyA
            },
            a: m.margin,
            b: other.and_then(|n| n.margin),
            delta: m
                .margin
                .zip(other.and_then(|n| n.margin))
                .map(|(p, q)| q - p),
            a_active: m.active,
            b_active: other.is_some_and(|n| n.active),
        });
    }
    for n in b
        .margins
        .iter()
        .filter(|n| !seen.contains(&(n.name.clone(), n.kind.clone())))
    {
        margins.push(MarginDelta {
            name: n.name.clone(),
            kind: n.kind.clone(),
            presence: Presence::OnlyB,
            a: None,
            b: n.margin,
            delta: None,
            a_active: false,
            b_active: n.active,
        });
    }

    let mut drivers = Vec::new();
    for m in &margins {
        if m.a_active != m.b_active {
            drivers.push(DriverChange {
                name: m.name.clone(),
                was_active: m.a_active,
                now_active: m.b_active,
            });
        }
    }

    let mut components = Vec::new();
    let mut names: Vec<&String> = a.components.iter().map(|c| &c.0).collect();
    for c in &b.components {
        if !names.contains(&&c.0) {
            names.push(&c.0);
        }
    }
    for n in names {
        let x = a.components.iter().find(|c| &c.0 == n).map(|c| c.1);
        let y = b.components.iter().find(|c| &c.0 == n).map(|c| c.1);
        components.push(ComponentDelta {
            name: n.clone(),
            presence: match (x, y) {
                (Some(_), Some(_)) => Presence::Both,
                (Some(_), None) => Presence::OnlyA,
                _ => Presence::OnlyB,
            },
            a: x,
            b: y,
            delta: y.unwrap_or(0.0) - x.unwrap_or(0.0),
            pct: pct(x, y),
        });
    }

    ResultDiff {
        feasible_a: a.feasible(),
        feasible_b: b.feasible(),
        propeller: a.propeller || b.propeller,
        method_change: (a.method != b.method).then(|| (a.method.clone(), b.method.clone())),
        objective_label: (a.objective_label.clone(), b.objective_label.clone()),
        metrics,
        margins,
        drivers,
        components,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summary::summarize;
    use acd_core::Project;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn same_result_is_empty() {
        let s = summarize(&fighter());
        assert!(diff_results(&s, &s).is_empty());
    }

    #[test]
    fn diff_is_antisymmetric() {
        let a = fighter();
        let mut b = a.clone();
        b.masses.payload.0 *= 1.2;
        b.aero.cd0 = 0.03;
        let (sa, sb) = (summarize(&a), summarize(&b));
        let (ab, ba) = (diff_results(&sa, &sb), diff_results(&sb, &sa));
        let obj = ab.metric("objective").unwrap();
        assert!(obj.delta.unwrap() > 0.0);
        for (x, y) in ab.metrics.iter().zip(&ba.metrics) {
            match (x.delta, y.delta) {
                (Some(p), Some(q)) => assert!((p + q).abs() < 1e-9 * (1.0 + p.abs()), "{}", x.key),
                (None, None) => {}
                _ => panic!("presence differs for {}", x.key),
            }
        }
        for (x, y) in ab.margins.iter().zip(&ba.margins) {
            if let (Some(p), Some(q)) = (x.delta, y.delta) {
                assert!((p + q).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn driver_and_margin_changes_are_reported() {
        let a = fighter();
        let mut b = a.clone();
        b.masses.payload.0 *= 1.5;
        let d = diff_results(&summarize(&a), &summarize(&b));
        assert!(d.metric("w0").unwrap().pct.unwrap() > 10.0);
        assert!(!d.margins.is_empty());
        assert_eq!(d.objective_label.0, d.objective_label.1);
    }

    #[test]
    fn formats_units() {
        assert_eq!(
            format_metric(MetricKind::Mass, 1000.0, UnitSystem::Si, false),
            "1000 kg"
        );
        assert!(
            format_metric(MetricKind::Mass, 1000.0, UnitSystem::Imperial, false).ends_with("lb")
        );
        assert_eq!(
            format_delta(MetricKind::Mass, -10.0, UnitSystem::Si, false),
            "-10 kg"
        );
    }
}
