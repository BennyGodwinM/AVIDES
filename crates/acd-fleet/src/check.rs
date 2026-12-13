//! "Where does my design sit": percentile and z-score of a sized design among historical aircraft.

use crate::stats::{normal_cdf, quantile, Fit};
use crate::{Class, Database, Filter, Metric, Propulsion, G};
use acd_core::Solution;

/// The numbers of a design that can be compared with the fleet (SI).
#[derive(Clone, Debug, Default)]
pub struct DesignMetrics {
    pub w0_kg: f64,
    pub empty_kg: Option<f64>,
    pub wing_area_m2: Option<f64>,
    pub wing_loading: Option<f64>,
    pub thrust_to_weight: Option<f64>,
    pub power_to_weight: Option<f64>,
}

impl DesignMetrics {
    /// Extract the comparable numbers from a solved project. `None` when the project has no
    /// feasible design point.
    pub fn from_solution(s: &Solution) -> Option<DesignMetrics> {
        let d = s.design.as_ref()?;
        let propeller = s.axis_label.starts_with("P/W");
        let w0 = d.sized.w0;
        Some(DesignMetrics {
            w0_kg: w0,
            empty_kg: (d.sized.empty > 0.0).then_some(d.sized.empty),
            wing_area_m2: (d.wing_area > 0.0).then_some(d.wing_area),
            wing_loading: Some(d.ws),
            thrust_to_weight: (!propeller).then_some(d.loading),
            power_to_weight: propeller.then_some(d.loading),
        })
    }

    pub fn value(&self, m: Metric) -> Option<f64> {
        match m {
            Metric::Mtow => Some(self.w0_kg),
            Metric::Empty => self.empty_kg,
            Metric::WingArea => self.wing_area_m2,
            Metric::WingLoading => self.wing_loading,
            Metric::ThrustToWeight => self.thrust_to_weight,
            Metric::PowerToWeight => self.power_to_weight,
            Metric::EmptyFraction => self.empty_kg.map(|e| e / self.w0_kg),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Within the middle 80 percent of the peers (10th to 90th percentile).
    Typical,
    High,
    Low,
    /// Beyond every peer, or more than 2 sigma from the log-normal fit.
    Outlier,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Typical => "typical",
            Verdict::High => "high",
            Verdict::Low => "low",
            Verdict::Outlier => "outlier",
        }
    }
}

#[derive(Clone, Debug)]
pub struct MetricCheck {
    pub metric: Metric,
    pub value: f64,
    /// Peers having this metric.
    pub n: usize,
    /// Fraction of peers below the design (0 to 100).
    pub percentile: f64,
    /// ln-space z-score against the peers (None if the spread is zero).
    pub z: Option<f64>,
    pub p10: f64,
    pub median: f64,
    pub p90: f64,
    pub min: f64,
    pub max: f64,
    pub verdict: Verdict,
    /// Nearest peer by relative distance in this metric.
    pub nearest: String,
}

/// Default peer group when the project does not name a class: fixed-wing aircraft (no rotorcraft,
/// gliders or jet VTOL) with the same kind of engine, propeller (piston or turboprop) or jet.
pub fn default_peers(propeller: bool) -> Filter {
    Filter {
        classes: Class::ALL
            .into_iter()
            .filter(|c| {
                !matches!(
                    c,
                    Class::Helicopter | Class::Tiltrotor | Class::Glider | Class::Vtol
                )
            })
            .collect(),
        propulsion: if propeller {
            vec![Propulsion::Piston, Propulsion::Turboprop]
        } else {
            vec![Propulsion::Turbojet, Propulsion::Turbofan]
        },
        ..Default::default()
    }
}

/// Compare a design with the aircraft selected by `filter`.
pub fn check_design(db: &Database, filter: &Filter, d: &DesignMetrics) -> Vec<MetricCheck> {
    let metrics = [
        Metric::Mtow,
        Metric::WingLoading,
        Metric::ThrustToWeight,
        Metric::PowerToWeight,
        Metric::EmptyFraction,
        Metric::WingArea,
    ];
    let mut out = Vec::new();
    for m in metrics {
        let Some(v) = d.value(m).filter(|v| v.is_finite() && *v > 0.0) else {
            continue;
        };
        let mut peers: Vec<(f64, &str)> = db
            .filter(filter)
            .filter_map(|a| {
                m.value(a)
                    .filter(|x| *x > 0.0)
                    .map(|x| (x, a.name.as_str()))
            })
            .collect();
        if peers.len() < 3 {
            continue;
        }
        peers.sort_by(|a, b| a.0.total_cmp(&b.0));
        let vals: Vec<f64> = peers.iter().map(|p| p.0).collect();
        let below = vals.iter().filter(|x| **x < v).count() as f64;
        let equal = vals.iter().filter(|x| **x == v).count() as f64;
        let percentile = 100.0 * (below + 0.5 * equal) / vals.len() as f64;
        let ln: Vec<f64> = vals.iter().map(|x| x.ln()).collect();
        let mean = ln.iter().sum::<f64>() / ln.len() as f64;
        let sd =
            (ln.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (ln.len() as f64 - 1.0)).sqrt();
        let z = (sd > 0.0).then(|| (v.ln() - mean) / sd);
        let (p10, median, p90) = (
            quantile(&vals, 0.1),
            quantile(&vals, 0.5),
            quantile(&vals, 0.9),
        );
        let verdict = if v < vals[0] || v > vals[vals.len() - 1] || z.is_some_and(|z| z.abs() > 2.0)
        {
            Verdict::Outlier
        } else if v > p90 {
            Verdict::High
        } else if v < p10 {
            Verdict::Low
        } else {
            Verdict::Typical
        };
        let nearest = peers
            .iter()
            .min_by(|a, b| (a.0 / v).ln().abs().total_cmp(&(b.0 / v).ln().abs()))
            .map(|p| p.1.to_string())
            .unwrap_or_default();
        out.push(MetricCheck {
            metric: m,
            value: v,
            n: vals.len(),
            percentile,
            z,
            p10,
            median,
            p90,
            min: vals[0],
            max: vals[vals.len() - 1],
            verdict,
            nearest,
        });
    }
    out
}

/// Residual of the design's empty mass against the empty-fraction regression of its peers:
/// standardised residual (z) and the prediction at the design's W0.
pub fn empty_mass_residual(
    db: &Database,
    filter: &Filter,
    d: &DesignMetrics,
) -> Option<(Fit, f64, f64)> {
    let e = d.empty_kg?;
    let fit = db.empty_fraction_fit(filter)?;
    let frac = e / d.w0_kg;
    let z = fit.z(d.w0_kg, frac)?;
    let pred = fit.predict(d.w0_kg);
    Some((fit, pred, z))
}

/// Two-sided probability (percent) that a log-normal peer is at least as far from the median.
pub fn two_sided_p(z: f64) -> f64 {
    200.0 * (1.0 - normal_cdf(z.abs()))
}

/// W0 in newtons (for callers that hold a mass).
pub fn weight_n(kg: f64) -> f64 {
    kg * G
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Class;

    #[test]
    fn a_c172_like_design_is_typical_for_ga_single() {
        let db = Database::builtin();
        let d = DesignMetrics {
            w0_kg: 1111.0,
            empty_kg: Some(760.0),
            wing_area_m2: Some(16.2),
            wing_loading: Some(1111.0 * G / 16.2),
            thrust_to_weight: None,
            power_to_weight: Some(119_000.0 / (1111.0 * G)),
        };
        let r = check_design(&db, &Filter::class(Class::GaSingle), &d);
        assert!(r.len() >= 4);
        for c in &r {
            assert!(
                c.verdict != Verdict::Outlier,
                "{:?} {:?}",
                c.metric,
                c.value
            );
            assert!((0.0..=100.0).contains(&c.percentile));
        }
        let ws = r.iter().find(|c| c.metric == Metric::WingLoading).unwrap();
        assert!(
            ws.percentile > 15.0 && ws.percentile < 85.0,
            "{}",
            ws.percentile
        );
    }

    #[test]
    fn a_fighter_wing_loading_is_an_outlier_among_gliders() {
        let db = Database::builtin();
        let d = DesignMetrics {
            w0_kg: 20000.0,
            wing_loading: Some(5000.0),
            ..Default::default()
        };
        let r = check_design(&db, &Filter::class(Class::Glider), &d);
        let ws = r.iter().find(|c| c.metric == Metric::WingLoading).unwrap();
        assert_eq!(ws.verdict, Verdict::Outlier);
        assert!(ws.percentile > 99.0);
    }

    #[test]
    fn empty_mass_residual_of_the_fitted_value_is_zero() {
        let db = Database::builtin();
        let f = Filter::class(Class::Fighter);
        let fit = db.empty_fraction_fit(&f).unwrap();
        let w0 = 20_000.0;
        let frac = fit.predict(w0);
        let d = DesignMetrics {
            w0_kg: w0,
            empty_kg: Some(frac * w0),
            ..Default::default()
        };
        let (_, pred, z) = empty_mass_residual(&db, &f, &d).unwrap();
        assert!((pred - frac).abs() < 1e-9 && z.abs() < 1e-9);
    }
}
