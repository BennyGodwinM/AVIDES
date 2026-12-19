//! Multi-objective trade studies over the (W/S, T/W) design space.
//!
//! A *candidate* is a feasible `(W/S, loading)` pair (either a grid cell above the
//! constraint boundary or a point exactly on the boundary) that closes the weight
//! sizing.  Each candidate is scored on a set of [`Metric`]s, all of which are
//! minimised.  [`pareto_front`] returns the non-dominated set (computed in parallel)
//! and [`weighted_sweep`] sweeps weighted-sum scalarisations of the same metrics.
//! Everything is SI internally; use [`Metric::display`] for presentation units.

use crate::atmosphere::G0;
use crate::project::Project;
use crate::solve::Solution;
use crate::units::{Dim, UnitSystem};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// A quantity to minimise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    TakeoffWeight,
    EmptyWeight,
    FuelWeight,
    WingArea,
    /// Sea-level static thrust (N) or power (W) of the installed engines.
    InstalledPower,
    /// RDT&E plus flyaway cost per aircraft (USD, Raymer DAPCA IV).
    Cost,
}

impl Metric {
    pub const ALL: [Metric; 6] = [
        Metric::TakeoffWeight,
        Metric::EmptyWeight,
        Metric::FuelWeight,
        Metric::WingArea,
        Metric::InstalledPower,
        Metric::Cost,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Metric::TakeoffWeight => "takeoff weight",
            Metric::EmptyWeight => "empty weight",
            Metric::FuelWeight => "fuel weight",
            Metric::WingArea => "wing area",
            Metric::InstalledPower => "installed thrust/power",
            Metric::Cost => "cost per aircraft",
        }
    }

    /// Parse a CLI/UI token such as `w0`, `empty`, `fuel`, `area`, `thrust`.
    pub fn parse(s: &str) -> Option<Metric> {
        match s.trim().to_ascii_lowercase().as_str() {
            "w0" | "mtow" | "takeoff" | "takeoff_weight" | "tow" => Some(Metric::TakeoffWeight),
            "we" | "empty" | "empty_weight" => Some(Metric::EmptyWeight),
            "wf" | "fuel" | "fuel_weight" => Some(Metric::FuelWeight),
            "s" | "area" | "wing_area" => Some(Metric::WingArea),
            "thrust" | "power" | "installed" | "installed_power" | "t" | "p" => {
                Some(Metric::InstalledPower)
            }
            "cost" | "usd" | "price" => Some(Metric::Cost),
            _ => None,
        }
    }

    /// Convert an SI value for display, returning `(value, unit)`.
    pub fn display(self, u: UnitSystem, propeller: bool, si: f64) -> (f64, &'static str) {
        match self {
            Metric::TakeoffWeight | Metric::EmptyWeight | Metric::FuelWeight => {
                u.show(Dim::Mass, si)
            }
            Metric::WingArea => u.show(Dim::Area, si),
            Metric::InstalledPower if propeller => match u {
                UnitSystem::Si => (si / 1000.0, "kW"),
                UnitSystem::Imperial => (si / 745.699_872, "hp"),
            },
            Metric::InstalledPower => u.show(Dim::Force, si),
            Metric::Cost => (si / 1.0e6, "M USD"),
        }
    }
}

/// One feasible design with all metrics evaluated (SI).
#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    pub ws: f64,
    pub loading: f64,
    /// Takeoff mass, empty mass, fuel mass (kg), wing area (m2), installed thrust/power (N or W).
    pub w0: f64,
    pub empty: f64,
    pub fuel: f64,
    pub wing_area: f64,
    pub installed: f64,
    /// Cost per aircraft (USD, DAPCA IV).
    pub cost: f64,
    /// True when `loading` equals the constraint boundary at this `ws`.
    pub on_boundary: bool,
}

impl Candidate {
    pub fn metric(&self, m: Metric) -> f64 {
        match m {
            Metric::TakeoffWeight => self.w0,
            Metric::EmptyWeight => self.empty,
            Metric::FuelWeight => self.fuel,
            Metric::WingArea => self.wing_area,
            Metric::InstalledPower => self.installed,
            Metric::Cost => self.cost,
        }
    }
}

/// A point on the Pareto front, ready to plot.
#[derive(Clone, Debug, Serialize)]
pub struct FrontPoint {
    pub candidate: Candidate,
    /// Objective values in the order of [`ParetoResult::objectives`].
    pub values: Vec<f64>,
    /// Normalised weighted-sum score in [0, 1] (0 = best), if weights were supplied.
    pub score: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ParetoResult {
    pub objectives: Vec<Metric>,
    pub candidates_evaluated: usize,
    /// Sorted by the first objective (ascending), ties by (ws, loading).
    pub front: Vec<FrontPoint>,
    /// Index into `front` of the best weighted-sum point, when weights were supplied.
    pub best_score: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WeightedPoint {
    pub weights: Vec<f64>,
    pub candidate: Candidate,
    pub values: Vec<f64>,
    pub score: f64,
}

/// All feasible candidates: grid cells above the boundary plus the boundary itself.
pub fn candidates(p: &Project, s: &Solution) -> Vec<Candidate> {
    let nws = s.surface.ws.len();
    let cost_in = p.cost_inputs().unwrap_or_default();
    let vmax = crate::cost::max_speed_kmh(&p.constraints);
    let mmax = crate::cost::max_mach(&p.constraints);
    let propeller = p.propulsion.is_propeller();
    // Same model as the solver: resolved layout, weight model and aero. The mission fuel
    // fraction depends only on W/S, so integrate it once per wing-loading column.
    let res = p.resolve();
    let ff = |ws: f64| {
        crate::mission::fuel_fraction(&p.mission, &res.aero, ws, p.masses.fuel_reserve_factor)
            .fuel_fraction
    };
    let col_ff: Vec<f64> = s.surface.ws.par_iter().map(|&ws| ff(ws)).collect();
    let curve_ff: Vec<f64> = s.curve.par_iter().map(|c| ff(c.ws)).collect();
    let eval = |ws: f64, l: f64, fuel_fraction: f64, on_boundary: bool| -> Option<Candidate> {
        let z = crate::sizing::size_core(
            &p.masses,
            &p.weight_model,
            &res.layout,
            fuel_fraction,
            &res.aero,
            ws,
            l,
        )?;
        let w_n = z.w0 * G0;
        Some(Candidate {
            ws,
            loading: l,
            w0: z.w0,
            empty: z.empty,
            fuel: z.fuel,
            wing_area: w_n / ws,
            installed: l * w_n,
            cost: crate::cost::estimate(&cost_in, z.empty, vmax, mmax, l * w_n, propeller)
                .per_aircraft,
            on_boundary,
        })
    };
    let mut out: Vec<Candidate> = s
        .curve
        .par_iter()
        .zip(curve_ff.par_iter())
        .filter_map(|(c, &f)| eval(c.ws, c.required?, f, true))
        .collect();
    let cells: Vec<Candidate> = s
        .surface
        .loading
        .par_iter()
        .enumerate()
        .flat_map_iter(|(i, &l)| {
            let (eval, col_ff) = (&eval, &col_ff);
            (0..nws).filter_map(move |j| {
                s.surface.objective[i * nws + j]?;
                eval(s.surface.ws[j], l, col_ff[j], false)
            })
        })
        .collect();
    out.extend(cells);
    out
}

/// `a` dominates `b` when it is no worse everywhere and strictly better somewhere.
pub fn dominates(a: &[f64], b: &[f64]) -> bool {
    let mut strictly = false;
    for (x, y) in a.iter().zip(b) {
        if x > y {
            return false;
        }
        if x < y {
            strictly = true;
        }
    }
    strictly
}

fn cmp_vec(a: &[f64], b: &[f64]) -> Ordering {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.total_cmp(y))
        .find(|o| o.is_ne())
        .unwrap_or(Ordering::Equal)
}

/// Skyline of a set of (index, values) rows, minimising all coordinates.
fn skyline(mut rows: Vec<(usize, Vec<f64>)>) -> Vec<(usize, Vec<f64>)> {
    // Lexicographic order guarantees no later row dominates an earlier one.
    rows.sort_by(|a, b| cmp_vec(&a.1, &b.1).then(a.0.cmp(&b.0)));
    let mut front: Vec<(usize, Vec<f64>)> = Vec::new();
    for r in rows {
        if !front.iter().any(|f| dominates(&f.1, &r.1) || f.1 == r.1) {
            front.push(r);
        }
    }
    front
}

/// Indices of the non-dominated rows of `points` (all coordinates minimised), computed in
/// parallel by merging per-chunk skylines.  Exact duplicates keep only the lowest index.
/// The result is sorted lexicographically by value.
pub fn non_dominated(points: &[Vec<f64>]) -> Vec<usize> {
    let merged = points
        .par_chunks(2048)
        .enumerate()
        .map(|(c, chunk)| {
            skyline(
                chunk
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (c * 2048 + i, v.clone()))
                    .collect(),
            )
        })
        .reduce(Vec::new, |mut a, b| {
            a.extend(b);
            skyline(a)
        });
    skyline(merged).into_iter().map(|(i, _)| i).collect()
}

fn normalised_scores(values: &[Vec<f64>], weights: &[f64]) -> Vec<f64> {
    let k = weights.len();
    let (mut lo, mut hi) = (vec![f64::INFINITY; k], vec![f64::NEG_INFINITY; k]);
    for v in values {
        for j in 0..k {
            lo[j] = lo[j].min(v[j]);
            hi[j] = hi[j].max(v[j]);
        }
    }
    let wsum: f64 = weights.iter().sum::<f64>().max(f64::MIN_POSITIVE);
    values
        .iter()
        .map(|v| {
            (0..k)
                .map(|j| {
                    weights[j] / wsum
                        * if hi[j] > lo[j] {
                            (v[j] - lo[j]) / (hi[j] - lo[j])
                        } else {
                            0.0
                        }
                })
                .sum()
        })
        .collect()
}

/// Non-dominated front over the feasible design space for `objectives` (at least one).
/// With `weights` (same length as `objectives`) each point also receives a normalised
/// weighted-sum score and `best_score` marks the winner.
pub fn pareto_front(
    p: &Project,
    s: &Solution,
    objectives: &[Metric],
    weights: Option<&[f64]>,
) -> ParetoResult {
    let cands = candidates(p, s);
    front_of(cands, objectives, weights)
}

/// Same as [`pareto_front`] for an explicit candidate list (useful for tests and reuse).
pub fn front_of(
    cands: Vec<Candidate>,
    objectives: &[Metric],
    weights: Option<&[f64]>,
) -> ParetoResult {
    let n = cands.len();
    let vals: Vec<Vec<f64>> = cands
        .par_iter()
        .map(|c| objectives.iter().map(|&m| c.metric(m)).collect())
        .collect();
    let mut idx = non_dominated(&vals);
    idx.sort_by(|&a, &b| {
        cmp_vec(&vals[a], &vals[b])
            .then(cands[a].ws.total_cmp(&cands[b].ws))
            .then(cands[a].loading.total_cmp(&cands[b].loading))
    });
    let fv: Vec<Vec<f64>> = idx.iter().map(|&i| vals[i].clone()).collect();
    let scores = weights
        .filter(|w| w.len() == objectives.len())
        .map(|w| normalised_scores(&fv, w));
    let best_score = scores.as_ref().and_then(|sc| {
        sc.iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
    });
    let front = idx
        .into_iter()
        .enumerate()
        .map(|(k, i)| FrontPoint {
            candidate: cands[i].clone(),
            values: vals[i].clone(),
            score: scores.as_ref().map(|s| s[k]),
        })
        .collect();
    ParetoResult {
        objectives: objectives.to_vec(),
        candidates_evaluated: n,
        front,
        best_score,
    }
}

/// Weight vectors on the simplex lattice with `divisions` steps per axis.
pub fn simplex_weights(k: usize, divisions: usize) -> Vec<Vec<f64>> {
    fn rec(k: usize, left: usize, d: usize, cur: &mut Vec<f64>, out: &mut Vec<Vec<f64>>) {
        if k == 1 {
            cur.push(left as f64 / d as f64);
            out.push(cur.clone());
            cur.pop();
            return;
        }
        for i in 0..=left {
            cur.push(i as f64 / d as f64);
            rec(k - 1, left - i, d, cur, out);
            cur.pop();
        }
    }
    let mut out = Vec::new();
    if k > 0 && divisions > 0 {
        rec(k, divisions, divisions, &mut Vec::new(), &mut out);
    }
    out
}

/// Weighted-sum sweep: for each weight vector on the simplex lattice, the candidate that
/// minimises the normalised weighted sum.  Evaluated in parallel over the weight vectors.
pub fn weighted_sweep(
    p: &Project,
    s: &Solution,
    objectives: &[Metric],
    divisions: usize,
) -> Vec<WeightedPoint> {
    sweep_of(&candidates(p, s), objectives, divisions)
}

pub fn sweep_of(
    cands: &[Candidate],
    objectives: &[Metric],
    divisions: usize,
) -> Vec<WeightedPoint> {
    if cands.is_empty() {
        return Vec::new();
    }
    let vals: Vec<Vec<f64>> = cands
        .iter()
        .map(|c| objectives.iter().map(|&m| c.metric(m)).collect())
        .collect();
    let k = objectives.len();
    let (mut lo, mut hi) = (vec![f64::INFINITY; k], vec![f64::NEG_INFINITY; k]);
    for v in &vals {
        for j in 0..k {
            lo[j] = lo[j].min(v[j]);
            hi[j] = hi[j].max(v[j]);
        }
    }
    let norm: Vec<Vec<f64>> = vals
        .iter()
        .map(|v| {
            (0..k)
                .map(|j| {
                    if hi[j] > lo[j] {
                        (v[j] - lo[j]) / (hi[j] - lo[j])
                    } else {
                        0.0
                    }
                })
                .collect()
        })
        .collect();
    simplex_weights(k, divisions)
        .into_par_iter()
        .map(|w| {
            let score = |i: usize| -> f64 { (0..k).map(|j| w[j] * norm[i][j]).sum() };
            let best = (0..cands.len())
                .min_by(|&a, &b| {
                    score(a)
                        .total_cmp(&score(b))
                        .then(cmp_vec(&vals[a], &vals[b]))
                        .then(a.cmp(&b))
                })
                .unwrap_or(0);
            WeightedPoint {
                score: score(best),
                weights: w,
                candidate: cands[best].clone(),
                values: vals[best].clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Pareto candidates must use the same weight model and layout as the solver: no
    /// candidate may be lighter than the solver's optimum (it was 10% lighter for the BWB).
    #[test]
    fn candidates_use_the_solver_model() {
        let text = include_str!("../../../examples/layout_blended_wing_body.toml");
        let p = Project::from_toml(text).unwrap();
        let s = crate::solve::solve(&p);
        let best = s.design.as_ref().unwrap().sized.w0;
        let min = candidates(&p, &s)
            .iter()
            .map(|c| c.w0)
            .fold(f64::INFINITY, f64::min);
        assert!(min >= best * 0.995, "candidate {min} vs solver {best}");
    }

    fn cand(w0: f64, fuel: f64) -> Candidate {
        Candidate {
            ws: w0,
            loading: fuel,
            w0,
            empty: 0.0,
            fuel,
            wing_area: 1.0,
            installed: 1.0,
            cost: 1.0,
            on_boundary: false,
        }
    }

    #[test]
    fn known_front_is_reproduced() {
        // Convex staircase front plus dominated interior points.
        let front_pts = [(1.0, 9.0), (2.0, 5.0), (3.0, 3.0), (5.0, 2.0), (9.0, 1.0)];
        let mut c: Vec<Candidate> = front_pts.iter().map(|&(a, b)| cand(a, b)).collect();
        for i in 0..200 {
            let (a, b) = front_pts[i % 5];
            c.push(cand(
                a + 0.1 + (i % 7) as f64 * 0.3,
                b + 0.2 + (i % 11) as f64 * 0.2,
            ));
        }
        let r = front_of(c, &[Metric::TakeoffWeight, Metric::FuelWeight], None);
        let got: Vec<(f64, f64)> = r.front.iter().map(|f| (f.values[0], f.values[1])).collect();
        assert_eq!(got, front_pts.to_vec());
        assert_eq!(r.candidates_evaluated, 205);
    }

    #[test]
    fn no_point_dominates_another_on_random_data() {
        let mut x = 12345u64;
        let mut rnd = || {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (x >> 33) as f64 / (1u64 << 31) as f64
        };
        let pts: Vec<Vec<f64>> = (0..6000).map(|_| vec![rnd(), rnd(), rnd()]).collect();
        let nd = non_dominated(&pts);
        assert!(!nd.is_empty());
        for &i in &nd {
            for &j in &nd {
                assert!(!dominates(&pts[i], &pts[j]));
            }
        }
        // Every excluded point is dominated by (or equal to) a front member.
        for (k, p) in pts.iter().enumerate() {
            if !nd.contains(&k) {
                assert!(nd.iter().any(|&i| dominates(&pts[i], p) || pts[i] == *p));
            }
        }
        // Deterministic.
        assert_eq!(nd, non_dominated(&pts));
    }

    #[test]
    fn weighted_sweep_hits_extremes_and_lies_on_front() {
        let c: Vec<Candidate> = [
            (1.0, 9.0),
            (2.0, 5.0),
            (3.0, 3.0),
            (5.0, 2.0),
            (9.0, 1.0),
            (6.0, 6.0),
        ]
        .iter()
        .map(|&(a, b)| cand(a, b))
        .collect();
        let sw = sweep_of(&c, &[Metric::TakeoffWeight, Metric::FuelWeight], 10);
        assert_eq!(sw.len(), 11);
        assert_eq!(sw[0].values, vec![9.0, 1.0]); // weights (0,1): min fuel
        assert_eq!(sw[10].values, vec![1.0, 9.0]); // weights (1,0): min w0
        assert!(sw.iter().all(|w| w.values != vec![6.0, 6.0]));
    }

    #[test]
    fn simplex_lattice_size() {
        assert_eq!(simplex_weights(3, 4).len(), 15);
        assert!(simplex_weights(3, 4)
            .iter()
            .all(|w| (w.iter().sum::<f64>() - 1.0).abs() < 1e-12));
    }

    #[test]
    fn example_project_front_is_consistent() {
        let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let s = crate::solve(&p);
        let r = pareto_front(
            &p,
            &s,
            &[Metric::TakeoffWeight, Metric::InstalledPower],
            Some(&[0.5, 0.5]),
        );
        assert!(r.front.len() > 3);
        assert!(r.best_score.is_some());
        for a in &r.front {
            for b in &r.front {
                assert!(!dominates(&a.values, &b.values));
            }
        }
        // Min takeoff weight on the front matches the solver's optimum within grid tolerance.
        let d = s.design.as_ref().unwrap();
        assert!(r.front[0].values[0] >= d.sized.w0 * (1.0 - 1e-6));
        assert!(r.front[0].values[0] <= d.sized.w0 * 1.01);
        let again = pareto_front(
            &p,
            &s,
            &[Metric::TakeoffWeight, Metric::InstalledPower],
            Some(&[0.5, 0.5]),
        );
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            serde_json::to_string(&again).unwrap()
        );
    }
}
