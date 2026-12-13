//! Generic N-parameter design of experiments: full factorial, Latin hypercube or random samples
//! of any inputs (or the design variables `design.ws`, `design.loading`), evaluated in parallel
//! and exported as CSV or JSON.

use crate::eval::{evaluate, DesignMode, Out, Outputs};
use crate::params::{is_design_var, set_param, DESIGN_LOADING, DESIGN_WS};
use crate::{Progress, TradeError};
use acd_core::Project;
use rayon::prelude::*;
use serde::Serialize;

/// Hard cap on the number of runs of one study.
pub const MAX_RUNS: usize = 200_000;

#[derive(Clone, Debug, Serialize)]
pub struct DoeAxis {
    pub id: String,
    pub lo: f64,
    pub hi: f64,
    /// Levels for the full factorial (ignored by the sampled designs).
    pub levels: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Sampling {
    /// Every combination of the axes' levels.
    Grid,
    /// Latin hypercube of `n` points: one point in each of `n` strata per axis.
    Lhs { n: usize, seed: u64 },
    /// `n` uniform random points.
    Random { n: usize, seed: u64 },
}

#[derive(Clone, Debug, Serialize)]
pub struct DoeSpec {
    pub axes: Vec<DoeAxis>,
    pub sampling: Sampling,
}

#[derive(Clone, Debug, Serialize)]
pub struct DoeRow {
    pub inputs: Vec<f64>,
    pub outputs: Option<Outputs>,
    pub feasible: bool,
    pub violated: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DoeResult {
    pub ids: Vec<String>,
    pub rows: Vec<DoeRow>,
}

struct Rng(u64);
impl Rng {
    /// splitmix64: deterministic and good enough for sampling.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Unit-cube sample points for the design (rows of `dim` numbers in `[0, 1]`).
fn unit_points(spec: &DoeSpec) -> Vec<Vec<f64>> {
    let d = spec.axes.len();
    match spec.sampling {
        Sampling::Grid => {
            let mut pts: Vec<Vec<f64>> = vec![Vec::new()];
            for ax in &spec.axes {
                let n = ax.levels.max(1);
                let mut next = Vec::with_capacity(pts.len() * n);
                for p in &pts {
                    for i in 0..n {
                        let mut q = p.clone();
                        q.push(if n == 1 {
                            0.5
                        } else {
                            i as f64 / (n - 1) as f64
                        });
                        next.push(q);
                    }
                }
                pts = next;
            }
            pts
        }
        Sampling::Random { n, seed } => {
            let mut r = Rng(seed);
            (0..n).map(|_| (0..d).map(|_| r.next()).collect()).collect()
        }
        Sampling::Lhs { n, seed } => {
            let mut r = Rng(seed);
            let mut cols: Vec<Vec<f64>> = Vec::new();
            for _ in 0..d {
                let mut perm: Vec<usize> = (0..n).collect();
                for i in (1..n).rev() {
                    let j = (r.next() * (i + 1) as f64) as usize;
                    perm.swap(i, j.min(i));
                }
                cols.push(
                    perm.into_iter()
                        .map(|k| (k as f64 + r.next()) / n as f64)
                        .collect(),
                );
            }
            (0..n)
                .map(|i| cols.iter().map(|c| c[i]).collect())
                .collect()
        }
    }
}

/// Number of runs the spec will produce.
pub fn run_count(spec: &DoeSpec) -> usize {
    match spec.sampling {
        Sampling::Grid => spec.axes.iter().map(|a| a.levels.max(1)).product(),
        Sampling::Lhs { n, .. } | Sampling::Random { n, .. } => n,
    }
}

pub fn doe(
    p: &Project,
    spec: &DoeSpec,
    progress: Option<&Progress>,
) -> Result<DoeResult, TradeError> {
    if spec.axes.is_empty() {
        return Err("a DOE needs at least one parameter".to_string().into());
    }
    for a in &spec.axes {
        if !(a.lo.is_finite() && a.hi.is_finite() && a.hi >= a.lo) {
            return Err(format!("{}: need lo <= hi", a.id).into());
        }
    }
    let ids: Vec<&str> = spec.axes.iter().map(|a| a.id.as_str()).collect();
    for (i, id) in ids.iter().enumerate() {
        if ids[..i].contains(id) {
            return Err(format!("parameter {id} appears twice").into());
        }
    }
    let n = run_count(spec);
    if n == 0 || n > MAX_RUNS {
        return Err(format!("{n} runs requested; the limit is {MAX_RUNS}").into());
    }
    let unit = unit_points(spec);
    Progress::start(progress, unit.len());
    let rows: Vec<DoeRow> = unit
        .par_iter()
        .map(|u| {
            let inputs: Vec<f64> = spec
                .axes
                .iter()
                .zip(u)
                .map(|(a, t)| a.lo + (a.hi - a.lo) * t)
                .collect();
            let mut row = DoeRow {
                inputs: inputs.clone(),
                outputs: None,
                feasible: false,
                violated: Vec::new(),
            };
            if Progress::stopped(progress) {
                return row;
            }
            let mut q = p.clone();
            let (mut ws, mut loading) = (None, None);
            let mut ok = true;
            for (a, &v) in spec.axes.iter().zip(&inputs) {
                match a.id.as_str() {
                    DESIGN_WS => ws = Some(v),
                    DESIGN_LOADING => loading = Some(v),
                    id if is_design_var(id) => {}
                    id => ok &= set_param(&mut q, id, v).is_ok(),
                }
            }
            if !ok || q.validate().is_err() {
                row.violated.push("invalid input".into());
            } else {
                let mode = if ws.is_some() || loading.is_some() {
                    DesignMode::Fixed { ws, loading }
                } else {
                    DesignMode::Optimum
                };
                match evaluate(&q, mode) {
                    Some(o) => {
                        row.feasible = o.feasible;
                        row.violated = o.violated.clone();
                        row.outputs = Some(o);
                    }
                    None => row.violated.push("no design".into()),
                }
            }
            Progress::tick(progress);
            row
        })
        .collect();
    Ok(DoeResult {
        ids: spec.axes.iter().map(|a| a.id.clone()).collect(),
        rows,
    })
}

impl DoeResult {
    pub fn to_csv(&self) -> String {
        let mut s = self.ids.join(",");
        s += ",feasible,violated";
        for o in Out::ALL {
            s += &format!(",{}", o.key());
        }
        s.push('\n');
        for r in &self.rows {
            let ins: Vec<String> = r.inputs.iter().map(|v| v.to_string()).collect();
            s += &ins.join(",");
            s += &format!(",{},\"{}\"", r.feasible, r.violated.join("; "));
            for o in Out::ALL {
                match &r.outputs {
                    Some(x) => s += &format!(",{}", x.get(o)),
                    None => s.push(','),
                }
            }
            s.push('\n');
        }
        s
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Row index of the feasible run with the lowest value of `objective`.
    pub fn best(&self, objective: Out) -> Option<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.feasible)
            .filter_map(|(i, r)| r.outputs.as_ref().map(|o| (i, o.get(objective))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    fn axes(p: &Project) -> Vec<DoeAxis> {
        vec![
            DoeAxis {
                id: "mass.payload".into(),
                lo: p.masses.payload.0 * 0.8,
                hi: p.masses.payload.0 * 1.2,
                levels: 3,
            },
            DoeAxis {
                id: "aero.cd0".into(),
                lo: p.aero.cd0 * 0.9,
                hi: p.aero.cd0 * 1.1,
                levels: 4,
            },
        ]
    }

    #[test]
    fn grid_has_all_combinations() {
        let p = fighter();
        let r = doe(
            &p,
            &DoeSpec {
                axes: axes(&p),
                sampling: Sampling::Grid,
            },
            None,
        )
        .unwrap();
        assert_eq!(r.rows.len(), 12);
        assert!(r.rows.iter().all(|x| x.feasible));
        let csv = r.to_csv();
        assert_eq!(csv.lines().count(), 13);
        assert!(csv.starts_with("mass.payload,aero.cd0,feasible,violated,w0"));
        assert!(r.to_json().contains("\"rows\""));
    }

    #[test]
    fn lhs_covers_every_stratum_and_is_deterministic() {
        let p = fighter();
        let spec = DoeSpec {
            axes: axes(&p),
            sampling: Sampling::Lhs { n: 10, seed: 7 },
        };
        let a = doe(&p, &spec, None).unwrap();
        let b = doe(&p, &spec, None).unwrap();
        assert_eq!(a.to_csv(), b.to_csv());
        let ax = &spec.axes[0];
        let mut strata: Vec<usize> = a
            .rows
            .iter()
            .map(|r| {
                (((r.inputs[0] - ax.lo) / (ax.hi - ax.lo)) * 10.0)
                    .floor()
                    .min(9.0) as usize
            })
            .collect();
        strata.sort();
        assert_eq!(strata, (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn rejects_duplicates_and_huge() {
        let p = fighter();
        let mut ax = axes(&p);
        ax.push(ax[0].clone());
        assert!(doe(
            &p,
            &DoeSpec {
                axes: ax,
                sampling: Sampling::Grid
            },
            None
        )
        .is_err());
        let spec = DoeSpec {
            axes: axes(&p),
            sampling: Sampling::Random {
                n: MAX_RUNS + 1,
                seed: 1,
            },
        };
        assert!(doe(&p, &spec, None).is_err());
    }
}
