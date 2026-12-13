//! Carpet plots in the sense of Raymer Sec. 19.4 (pp. 717 to 724), Nicolai Ch. 2 and Roskam Part I
//! Ch. 3: two parameters with N levels each are evaluated over the full grid; the results are
//! drawn in a plane of two output metrics (for example takeoff mass against fuel, or T/W
//! against W/S) as two families of iso-parameter curves. A cell is flagged infeasible when it has
//! no design, misses a constraint, or breaks a user limit; the optimum cell is the feasible one
//! with the lowest objective.
//!
//! Parameters may be any project input (see [`crate::params`]) or the design variables
//! `design.ws` and `design.loading`, which pin the design point (the classic T/W-W/S carpet).

use crate::eval::{evaluate, DesignMode, Out, Outputs};
use crate::params::{is_design_var, set_param, DESIGN_LOADING, DESIGN_WS};
use crate::{Progress, TradeError};
use acd_core::Project;
use rayon::prelude::*;
use serde::Serialize;

pub const MAX_LEVELS: usize = 60;

#[derive(Clone, Debug, Serialize)]
pub struct AxisSpec {
    pub id: String,
    pub lo: f64,
    pub hi: f64,
    pub n: usize,
}

impl AxisSpec {
    pub fn new(id: &str, lo: f64, hi: f64, n: usize) -> Self {
        AxisSpec {
            id: id.into(),
            lo,
            hi,
            n,
        }
    }
    /// Levels from `base (1 - frac)` to `base (1 + frac)`.
    pub fn around(id: &str, base: f64, frac: f64, n: usize) -> Self {
        Self::new(id, base * (1.0 - frac), base * (1.0 + frac), n)
    }
    pub fn levels(&self) -> Vec<f64> {
        if self.n <= 1 {
            return vec![0.5 * (self.lo + self.hi)];
        }
        (0..self.n)
            .map(|i| self.lo + (self.hi - self.lo) * i as f64 / (self.n - 1) as f64)
            .collect()
    }
}

/// A limit on an output: the cell is flagged when `min <= value <= max` fails.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct LimitSpec {
    pub out: Out,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CarpetSpec {
    /// First parameter (the curves of constant `a` run along `b`).
    pub a: AxisSpec,
    pub b: AxisSpec,
    /// Horizontal and vertical output of the carpet plane.
    pub x: Out,
    pub y: Out,
    /// Metric minimised to find the optimum cell.
    pub objective: Out,
    pub limits: Vec<LimitSpec>,
}

impl CarpetSpec {
    pub fn new(a: AxisSpec, b: AxisSpec) -> Self {
        CarpetSpec {
            a,
            b,
            x: Out::Fuel,
            y: Out::W0,
            objective: Out::W0,
            limits: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CarpetCell {
    pub ia: usize,
    pub ib: usize,
    pub a: f64,
    pub b: f64,
    pub outputs: Option<Outputs>,
    /// Has a design, meets every constraint and every limit.
    pub feasible: bool,
    /// What fails: constraint names, `no design`, `invalid input`, or `limit: <metric>`.
    pub violated: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Carpet {
    pub spec: CarpetSpec,
    pub a_levels: Vec<f64>,
    pub b_levels: Vec<f64>,
    /// `cells[ia * b_levels.len() + ib]`.
    pub cells: Vec<CarpetCell>,
    /// Index into `cells` of the lowest-objective feasible cell.
    pub optimum: Option<usize>,
    pub base: Option<Outputs>,
}

impl Carpet {
    pub fn cell(&self, ia: usize, ib: usize) -> &CarpetCell {
        &self.cells[ia * self.b_levels.len() + ib]
    }
    /// Curve of constant `a = a_levels[ia]` (runs over `b`): `(x, y)` per level, None where no design.
    pub fn iso_a(&self, ia: usize) -> Vec<Option<(f64, f64)>> {
        (0..self.b_levels.len())
            .map(|ib| self.xy(self.cell(ia, ib)))
            .collect()
    }
    pub fn iso_b(&self, ib: usize) -> Vec<Option<(f64, f64)>> {
        (0..self.a_levels.len())
            .map(|ia| self.xy(self.cell(ia, ib)))
            .collect()
    }
    fn xy(&self, c: &CarpetCell) -> Option<(f64, f64)> {
        c.outputs
            .as_ref()
            .map(|o| (o.get(self.spec.x), o.get(self.spec.y)))
    }
    pub fn feasible_count(&self) -> usize {
        self.cells.iter().filter(|c| c.feasible).count()
    }

    /// One row per grid cell with both parameters and every output.
    pub fn to_csv(&self) -> String {
        let mut s = format!(
            "ia,ib,{},{},feasible,violated",
            self.spec.a.id, self.spec.b.id
        );
        for o in Out::ALL {
            s += &format!(",{}", o.key());
        }
        s.push('\n');
        for c in &self.cells {
            s += &format!(
                "{},{},{},{},{},\"{}\"",
                c.ia,
                c.ib,
                c.a,
                c.b,
                c.feasible,
                c.violated.join("; ")
            );
            for o in Out::ALL {
                match &c.outputs {
                    Some(r) => s += &format!(",{}", r.get(o)),
                    None => s.push(','),
                }
            }
            s.push('\n');
        }
        s
    }
}

fn mode_for(a: &AxisSpec, b: &AxisSpec, va: f64, vb: f64) -> DesignMode {
    let (mut ws, mut loading) = (None, None);
    for (ax, v) in [(a, va), (b, vb)] {
        match ax.id.as_str() {
            DESIGN_WS => ws = Some(v),
            DESIGN_LOADING => loading = Some(v),
            _ => {}
        }
    }
    if ws.is_some() || loading.is_some() {
        DesignMode::Fixed { ws, loading }
    } else {
        DesignMode::Optimum
    }
}

fn check_axis(a: &AxisSpec) -> Result<(), TradeError> {
    if a.n < 2 || a.n > MAX_LEVELS {
        return Err(format!("{}: levels must be between 2 and {MAX_LEVELS}", a.id).into());
    }
    if !(a.lo.is_finite() && a.hi.is_finite() && a.hi > a.lo) {
        return Err(format!("{}: need lo < hi", a.id).into());
    }
    Ok(())
}

/// Evaluate the full grid in parallel.
pub fn carpet(
    p: &Project,
    spec: &CarpetSpec,
    progress: Option<&Progress>,
) -> Result<Carpet, TradeError> {
    check_axis(&spec.a)?;
    check_axis(&spec.b)?;
    if spec.a.id == spec.b.id {
        return Err("the two carpet parameters must differ".to_string().into());
    }
    let (la, lb) = (spec.a.levels(), spec.b.levels());
    let nb = lb.len();
    Progress::start(progress, la.len() * nb);
    let cells: Vec<CarpetCell> = (0..la.len() * nb)
        .into_par_iter()
        .map(|k| {
            let (ia, ib) = (k / nb, k % nb);
            let (va, vb) = (la[ia], lb[ib]);
            let mut cell = CarpetCell {
                ia,
                ib,
                a: va,
                b: vb,
                outputs: None,
                feasible: false,
                violated: Vec::new(),
            };
            if Progress::stopped(progress) {
                return cell;
            }
            let mut q = p.clone();
            let mut ok = true;
            for (ax, v) in [(&spec.a, va), (&spec.b, vb)] {
                if !is_design_var(&ax.id) && set_param(&mut q, &ax.id, v).is_err() {
                    ok = false;
                }
            }
            if !ok || q.validate().is_err() {
                cell.violated.push("invalid input".into());
            } else if let Some(o) = evaluate(&q, mode_for(&spec.a, &spec.b, va, vb)) {
                let mut bad = o.violated.clone();
                for l in &spec.limits {
                    let v = o.get(l.out);
                    if l.min.is_some_and(|m| v < m) || l.max.is_some_and(|m| v > m) {
                        bad.push(format!("limit: {}", l.out.label()));
                    }
                }
                cell.feasible = o.feasible && bad.is_empty();
                cell.violated = bad;
                cell.outputs = Some(o);
            } else {
                cell.violated.push("no design".into());
            }
            Progress::tick(progress);
            cell
        })
        .collect();
    let optimum = cells
        .iter()
        .enumerate()
        .filter(|(_, c)| c.feasible)
        .filter_map(|(i, c)| c.outputs.as_ref().map(|o| (i, o.get(spec.objective))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i);
    Ok(Carpet {
        spec: spec.clone(),
        a_levels: la,
        b_levels: lb,
        cells,
        optimum,
        base: evaluate(p, DesignMode::Optimum),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn ld_and_sfc_carpet_is_monotone() {
        let p = fighter();
        let mut spec = CarpetSpec::new(
            AxisSpec::new("aero.ld_factor", 0.9, 1.1, 3),
            AxisSpec::new("mission.sfc_factor", 0.9, 1.1, 4),
        );
        spec.x = Out::Fuel;
        spec.y = Out::W0;
        let c = carpet(&p, &spec, None).unwrap();
        assert_eq!(c.cells.len(), 12);
        assert!(c.cells.iter().all(|c| c.feasible));
        // Better L/D and lower SFC always lighten the aircraft.
        for ia in 0..3 {
            for ib in 1..4 {
                let (a, b) = (c.cell(ia, ib - 1), c.cell(ia, ib));
                assert!(b.outputs.as_ref().unwrap().w0 > a.outputs.as_ref().unwrap().w0);
            }
        }
        for ib in 0..4 {
            for ia in 1..3 {
                let (a, b) = (c.cell(ia - 1, ib), c.cell(ia, ib));
                assert!(b.outputs.as_ref().unwrap().w0 < a.outputs.as_ref().unwrap().w0);
            }
        }
        // The optimum is the high-L/D, low-SFC corner.
        let o = c.optimum.unwrap();
        assert_eq!((c.cells[o].ia, c.cells[o].ib), (2, 0));
        assert_eq!(c.iso_a(0).len(), 4);
    }

    #[test]
    fn tw_ws_carpet_flags_infeasible_corner() {
        let p = fighter();
        let o = evaluate(&p, DesignMode::Optimum).unwrap();
        let mut spec = CarpetSpec::new(
            AxisSpec::around(DESIGN_WS, o.ws, 0.3, 4),
            AxisSpec::new(DESIGN_LOADING, o.loading * 0.6, o.loading * 1.6, 5),
        );
        spec.x = Out::WingLoading;
        spec.y = Out::Loading;
        let c = carpet(&p, &spec, None).unwrap();
        assert!(c.feasible_count() > 0 && c.feasible_count() < c.cells.len());
        // The lowest T/W level is infeasible at every W/S.
        assert!((0..4).all(|ia| !c.cell(ia, 0).feasible));
        let opt = &c.cells[c.optimum.unwrap()];
        assert!(opt.feasible);
    }

    #[test]
    fn rejects_bad_spec() {
        let p = fighter();
        let s = CarpetSpec::new(
            AxisSpec::new("aero.cd0", 0.02, 0.01, 3),
            AxisSpec::new("aero.k1", 0.1, 0.2, 3),
        );
        assert!(carpet(&p, &s, None).is_err());
        let s = CarpetSpec::new(
            AxisSpec::new("aero.k1", 0.1, 0.2, 3),
            AxisSpec::new("aero.k1", 0.1, 0.2, 3),
        );
        assert!(carpet(&p, &s, None).is_err());
    }

    #[test]
    fn limits_flag_cells() {
        let p = fighter();
        let mut spec = CarpetSpec::new(
            AxisSpec::around("mass.payload", p.masses.payload.0, 0.5, 3),
            AxisSpec::around("aero.k1", p.aero.k1, 0.2, 3),
        );
        spec.limits.push(LimitSpec {
            out: Out::W0,
            min: None,
            max: evaluate(&p, DesignMode::Optimum).map(|o| o.w0),
        });
        let c = carpet(&p, &spec, None).unwrap();
        assert!(c
            .cells
            .iter()
            .any(|c| c.violated.iter().any(|v| v.starts_with("limit"))));
    }
}
