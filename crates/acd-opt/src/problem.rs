//! The constraint-diagram sizing problem as a nonlinear program, mirroring `python/acd_mdo`.
//!
//! Variables (scaled by their starting values, as the Python engine does): wing loading `ws`
//! and thrust or power loading. Constraints in `g <= 0` form:
//!
//! * `(required_i(ws) - loading) / loading_ref` for every thrust or power constraint, plus the
//!   layout's hover floor,
//! * `ws / ws_max_j - 1` for every wing-loading limit (stall, landing roll).
//!
//! Physics that is undefined at a trial point (a requirement the method calls impossible, a
//! diverging weight closure) is reported to the solver as "not evaluable", which makes the line
//! search back off; that replaces the Python engine's smooth reachability and closure rows.

use crate::slsqp::{fd_grad, Eval, Grad, Problem};
use acd_core::atmosphere::G0;
use acd_core::constraints::Limit;
use acd_core::methods::{self, Method};
use acd_core::project::Resolved;
use acd_core::sizing::{size_with, Sized};
use acd_core::Project;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjKind {
    TakeoffWeight,
    EmptyWeight,
    FuelWeight,
    WingArea,
    Installed,
}

impl ObjKind {
    pub const ALL: [ObjKind; 5] = [
        ObjKind::TakeoffWeight,
        ObjKind::EmptyWeight,
        ObjKind::FuelWeight,
        ObjKind::WingArea,
        ObjKind::Installed,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ObjKind::TakeoffWeight => "takeoff_weight",
            ObjKind::EmptyWeight => "empty_weight",
            ObjKind::FuelWeight => "fuel_weight",
            ObjKind::WingArea => "wing_area",
            ObjKind::Installed => "installed",
        }
    }

    pub fn parse(s: &str) -> Option<ObjKind> {
        ObjKind::ALL.into_iter().find(|k| k.name() == s)
    }

    pub fn value(self, s: &Sized, ws: f64, loading: f64) -> f64 {
        let weight_n = s.w0 * G0;
        match self {
            ObjKind::TakeoffWeight => s.w0,
            ObjKind::EmptyWeight => s.empty,
            ObjKind::FuelWeight => s.fuel,
            ObjKind::WingArea => weight_n / ws,
            ObjKind::Installed => loading * weight_n,
        }
    }
}

impl From<acd_core::sizing::Objective> for ObjKind {
    fn from(o: acd_core::sizing::Objective) -> Self {
        use acd_core::sizing::Objective as O;
        match o {
            O::TakeoffWeight => ObjKind::TakeoffWeight,
            O::EmptyWeight => ObjKind::EmptyWeight,
            O::FuelWeight => ObjKind::FuelWeight,
        }
    }
}

/// Weighted objective `sum w_k obj_k / ref_k`.
#[derive(Clone, Debug)]
pub struct Objective {
    pub terms: Vec<(ObjKind, f64)>,
}

#[derive(Clone, Debug)]
pub struct StartPoint {
    pub ws: f64,
    pub loading: f64,
    pub refs: Vec<(ObjKind, f64)>,
    pub max_required: f64,
    /// `(ws, required)` of the 200-point envelope scan.
    pub scan: Vec<(f64, Option<f64>)>,
}

#[derive(Debug, thiserror::Error)]
pub enum OptError {
    #[error("{0}")]
    Infeasible(String),
    #[error("invalid options: {0}")]
    Options(String),
    #[error("not supported by the native optimizer: {0}")]
    Unsupported(String),
}

/// How a constraint row is built, for the report.
#[derive(Clone, Debug)]
pub enum RowKind {
    Loading,
    HoverFloor,
    WingLoading { ws_max: f64 },
}

#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub kind: RowKind,
}

pub struct Sizing<'a> {
    pub p: &'a Project,
    pub res: Resolved,
    pub method: Method,
    pub objective: Objective,
    pub refs: Vec<(ObjKind, f64)>,
    pub ws_ref: f64,
    pub l_ref: f64,
    pub ws_bounds: (f64, f64),
    pub l_bounds: (f64, f64),
    pub rows: Vec<Row>,
}

pub struct Point {
    pub sized: Sized,
    pub required: Vec<Option<f64>>,
    pub required_loading: Option<f64>,
}

impl<'a> Sizing<'a> {
    /// Build the problem; fails when no design on the envelope is feasible.
    pub fn new(
        p: &'a Project,
        objective: Objective,
        ws_bounds: Option<(f64, f64)>,
        l_bounds: Option<(f64, f64)>,
    ) -> Result<(Sizing<'a>, StartPoint), OptError> {
        let res = p.resolve();
        let method = p.method;
        let (ws_lo, ws_hi) = ws_bounds.unwrap_or((p.sweep.ws_min.0, p.sweep.ws_max.0));
        let (cap, _) =
            methods::max_wing_loading(method, &res.constraints, &res.aero, &p.propulsion);
        // Wing-loading limits: constant ceilings. A limit the method calls impossible means no design exists.
        let mut limits = Vec::new();
        for c in res.constraints.iter().filter(|c| c.is_wing_loading_limit()) {
            match methods::evaluate(method, c, &res.aero, &p.propulsion, 1.0) {
                Limit::MaxWingLoading(w) => limits.push(Row {
                    name: c.name.clone(),
                    kind: RowKind::WingLoading { ws_max: w },
                }),
                _ => {
                    return Err(OptError::Infeasible(format!(
                        "constraint '{}': the {} method cannot meet this requirement",
                        c.name,
                        method.label()
                    )))
                }
            }
        }
        // Envelope scan for a starting point (same 200-point scan as the Python engine).
        let mut tmp = Sizing {
            p,
            res,
            method,
            objective: objective.clone(),
            refs: vec![],
            ws_ref: 1.0,
            l_ref: 1.0,
            ws_bounds: (ws_lo, ws_hi),
            l_bounds: (0.0, f64::INFINITY),
            rows: vec![],
        };
        let hi = ws_hi.min(cap).max(ws_lo * 1.0001);
        let n = 200;
        let mut scan = Vec::with_capacity(n);
        let mut ok: Vec<(f64, f64, Sized)> = Vec::new();
        for i in 0..n {
            let ws = ws_lo + (hi - ws_lo) * i as f64 / (n - 1) as f64;
            let b = tmp.boundary(ws);
            scan.push((ws, b.0));
            if let Some(req) = b.0 {
                if let Some(s) = tmp.size(ws, req) {
                    ok.push((ws, req, s));
                }
            }
        }
        if ok.is_empty() {
            return Err(OptError::Infeasible(
                "no feasible point on the constraint envelope; the requirements cannot all be met with this weight model".into(),
            ));
        }
        let refs_at = |s: &(f64, f64, Sized)| -> Vec<(ObjKind, f64)> {
            ObjKind::ALL
                .into_iter()
                .map(|k| {
                    let v = k.value(&s.2, s.0, s.1).abs();
                    (k, if v > 0.0 { v } else { 1.0 })
                })
                .collect()
        };
        let blend = |s: &(f64, f64, Sized), refs: &[(ObjKind, f64)]| -> f64 {
            objective
                .terms
                .iter()
                .map(|(k, w)| {
                    let r = refs.iter().find(|(kk, _)| kk == k).map_or(1.0, |x| x.1);
                    w * k.value(&s.2, s.0, s.1) / r
                })
                .sum()
        };
        let refs0 = refs_at(&ok[0]);
        let best = ok
            .iter()
            .min_by(|a, b| blend(a, &refs0).total_cmp(&blend(b, &refs0)))
            .expect("non-empty");
        let refs = refs_at(best);
        let max_required = scan.iter().filter_map(|s| s.1).fold(0.0_f64, f64::max);
        let (ws0, l0) = (best.0, best.1);
        // Rows: thrust constraints (and hover floor) then wing-loading limits.
        let b0 = tmp.p_boundary(ws0);
        let mut rows: Vec<Row> = b0
            .per_constraint
            .iter()
            .map(|(name, _)| Row {
                name: name.clone(),
                kind: RowKind::Loading,
            })
            .collect();
        if let Some((name, _)) = &tmp.res.layout.hover_floor {
            if let Some(r) = rows.last_mut() {
                if &r.name == name {
                    r.kind = RowKind::HoverFloor;
                }
            }
        }
        rows.extend(limits);
        let l_bounds = l_bounds.unwrap_or((1e-3 * max_required, 3.0 * max_required));
        tmp.refs = refs.clone();
        tmp.ws_ref = ws0;
        tmp.l_ref = l0;
        tmp.l_bounds = l_bounds;
        tmp.rows = rows;
        let start = StartPoint {
            ws: ws0,
            loading: l0,
            refs,
            max_required,
            scan,
        };
        Ok((tmp, start))
    }

    fn p_boundary(&self, ws: f64) -> acd_core::constraints::Boundary {
        let b = methods::boundary(
            self.method,
            &self.res.constraints,
            &self.res.aero,
            &self.p.propulsion,
            ws,
        );
        self.res.layout.apply_floor(b)
    }

    /// Required loading (None if some constraint is impossible) and per-constraint values.
    fn boundary(&self, ws: f64) -> (Option<f64>, Vec<Option<f64>>) {
        let b = self.p_boundary(ws);
        (
            b.required,
            b.per_constraint.into_iter().map(|x| x.1).collect(),
        )
    }

    pub fn size(&self, ws: f64, loading: f64) -> Option<Sized> {
        size_with(
            &self.p.masses,
            &self.p.weight_model,
            &self.res.layout,
            &self.p.mission,
            &self.res.aero,
            ws,
            loading,
        )
    }

    pub fn objective_of(&self, s: &Sized, ws: f64, loading: f64) -> f64 {
        self.objective
            .terms
            .iter()
            .map(|(k, w)| {
                let r = self
                    .refs
                    .iter()
                    .find(|(kk, _)| kk == k)
                    .map_or(1.0, |x| x.1);
                w * k.value(s, ws, loading) / r
            })
            .sum()
    }

    /// Physical value of one objective at a sized point.
    pub fn physical(&self, k: ObjKind, s: &Sized, ws: f64, loading: f64) -> f64 {
        k.value(s, ws, loading)
    }

    pub fn point(&self, ws: f64, loading: f64) -> Option<Point> {
        let sized = self.size(ws, loading)?;
        let (req, per) = self.boundary(ws);
        Some(Point {
            sized,
            required: per,
            required_loading: req,
        })
    }

    /// Row values `g` at physical `(ws, loading)`; `None` if a requirement is impossible.
    fn rows_at(&self, ws: f64, loading: f64, per: &[Option<f64>]) -> Option<Vec<f64>> {
        let mut g = Vec::with_capacity(self.rows.len());
        let mut k = 0;
        for r in &self.rows {
            match &r.kind {
                RowKind::Loading | RowKind::HoverFloor => {
                    g.push((per.get(k).copied().flatten()? - loading) / self.l_ref);
                    k += 1;
                }
                RowKind::WingLoading { ws_max } => g.push(ws / ws_max - 1.0),
            }
        }
        Some(g)
    }

    pub fn physical_x(&self, x: &[f64]) -> (f64, f64) {
        (x[0] * self.ws_ref, x[1] * self.l_ref)
    }
}

impl Problem for Sizing<'_> {
    fn n(&self) -> usize {
        2
    }
    fn m(&self) -> usize {
        self.rows.len()
    }
    fn lower(&self) -> Vec<f64> {
        vec![self.ws_bounds.0 / self.ws_ref, self.l_bounds.0 / self.l_ref]
    }
    fn upper(&self) -> Vec<f64> {
        vec![self.ws_bounds.1 / self.ws_ref, self.l_bounds.1 / self.l_ref]
    }
    fn eval(&self, x: &[f64]) -> Option<Eval> {
        let (ws, l) = self.physical_x(x);
        let (_, per) = self.boundary(ws);
        let g = self.rows_at(ws, l, &per)?;
        let s = self.size(ws, l)?;
        let f = self.objective_of(&s, ws, l);
        f.is_finite().then_some(Eval { f, g })
    }

    /// Analytic where the structure allows it: the loading enters the constraint rows linearly
    /// and the wing-loading rows only through `ws`. The remaining entries (objective, and the
    /// required loadings against `ws`) are central differences; any failed evaluation falls back
    /// to the generic finite-difference gradient.
    fn grad(&self, x: &[f64]) -> Option<Grad> {
        let (lo, hi) = (self.lower(), self.upper());
        let h = 1e-6;
        let mut df = vec![0.0; 2];
        // Objective: central differences in each variable.
        for j in 0..2 {
            let (mut xp, mut xm) = (x.to_vec(), x.to_vec());
            xp[j] = (x[j] + h * x[j].abs().max(1.0)).min(hi[j]);
            xm[j] = (x[j] - h * x[j].abs().max(1.0)).max(lo[j]);
            let f = |x: &[f64]| {
                let (ws, l) = self.physical_x(x);
                let s = self.size(ws, l)?;
                Some(self.objective_of(&s, ws, l))
            };
            match (f(&xp), f(&xm)) {
                (Some(a), Some(b)) if xp[j] > xm[j] => df[j] = (a - b) / (xp[j] - xm[j]),
                _ => return fd_grad(self, x),
            }
        }
        let (ws_p, ws_m) = (
            (x[0] + h * x[0].abs().max(1.0)).min(hi[0]),
            (x[0] - h * x[0].abs().max(1.0)).max(lo[0]),
        );
        let (_, per_p) = self.boundary(ws_p * self.ws_ref);
        let (_, per_m) = self.boundary(ws_m * self.ws_ref);
        let mut dg = vec![vec![0.0; 2]; self.rows.len()];
        let mut k = 0;
        for (i, r) in self.rows.iter().enumerate() {
            match &r.kind {
                RowKind::Loading | RowKind::HoverFloor => {
                    let (a, b) = match (
                        per_p.get(k).copied().flatten(),
                        per_m.get(k).copied().flatten(),
                    ) {
                        (Some(a), Some(b)) => (a, b),
                        _ => return fd_grad(self, x),
                    };
                    dg[i][0] = (a - b) / ((ws_p - ws_m) * self.l_ref);
                    dg[i][1] = -1.0;
                    k += 1;
                }
                RowKind::WingLoading { ws_max } => dg[i][0] = self.ws_ref / ws_max,
            }
        }
        Some(Grad { df, dg })
    }
}

impl<'a> Sizing<'a> {
    /// The same problem (scaling, bounds, row layout) for a perturbed project, used for
    /// post-optimal sensitivities. `None` if a wing-loading limit becomes impossible.
    pub fn with_project<'b>(&self, p2: &'b Project) -> Option<Sizing<'b>> {
        let res = p2.resolve();
        let mut limits = res.constraints.iter().filter(|c| c.is_wing_loading_limit());
        let mut rows = self.rows.clone();
        for r in rows.iter_mut() {
            if let RowKind::WingLoading { ws_max } = &mut r.kind {
                let c = limits.next()?;
                match methods::evaluate(p2.method, c, &res.aero, &p2.propulsion, 1.0) {
                    Limit::MaxWingLoading(w) => *ws_max = w,
                    _ => return None,
                }
            }
        }
        Some(Sizing {
            p: p2,
            res,
            method: p2.method,
            objective: self.objective.clone(),
            refs: self.refs.clone(),
            ws_ref: self.ws_ref,
            l_ref: self.l_ref,
            ws_bounds: self.ws_bounds,
            l_bounds: self.l_bounds,
            rows,
        })
    }

    /// Scaled objective and constraint rows at physical `(ws, loading)`.
    pub fn eval_physical(&self, ws: f64, loading: f64) -> Option<Eval> {
        self.eval(&[ws / self.ws_ref, loading / self.l_ref])
    }
}
