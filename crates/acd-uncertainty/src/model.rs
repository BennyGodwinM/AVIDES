//! Binding of parameter paths to the project, and the per-sample solver.
//!
//! A path such as `aero.cd0`, `mission.cruise.sfc` or `constraints.takeoff.distance` is resolved
//! once against the project's JSON form. Each sample then perturbs a copy of only the touched
//! sections (aero, one mission segment, one constraint, ...) and the solver runs on that copy.

use crate::spec::{InputSpec, SpecError};
use acd_core::constraints::Aero;
use acd_core::layout::{Layout, ResolvedLayout};
use acd_core::methods::{boundary, max_wing_loading};
use acd_core::mission::Segment;
use acd_core::propulsion::Propulsion;
use acd_core::sizing::{size_with, Masses, Sized};
use acd_core::weights::WeightModel;
use acd_core::{Project, Solution};
use serde_json::Value;

fn bad<T>(m: impl Into<String>) -> Result<T, SpecError> {
    Err(SpecError::Invalid(m.into()))
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Section {
    Aero,
    AeroCfd,
    Propulsion,
    Masses,
    WeightModel,
    Layout,
    Mission(usize),
    Constraint(usize),
}

/// The virtual factor on the statistical empty-weight fraction (`We/W0`) of the Raymer and
/// Roskam models; the project has no field for it, so it scales the layout's empty-weight factor.
pub const EMPTY_FRACTION_FACTOR: &str = "weight_model.empty_fraction_factor";

#[derive(Clone, Debug)]
enum Target {
    Json { section: Section, ptr: Vec<String> },
    EmptyFraction,
}

#[derive(Clone)]
pub struct Binder {
    base: Project,
    sections: Vec<(Section, Value)>,
    targets: Vec<Target>,
    pub names: Vec<String>,
    pub nominal: Vec<f64>,
    /// Physical bounds applied when the user gives none: `(min, max)`.
    pub default_bounds: Vec<(Option<f64>, Option<f64>)>,
}

/// A perturbed project plus the virtual empty-fraction factor.
pub struct Perturbed {
    pub project: Project,
    pub empty_factor: f64,
}

/// Every numeric parameter path of a project that can be made uncertain.
pub fn available_parameters(p: &Project) -> Vec<(String, f64)> {
    fn walk(prefix: &str, v: &Value, out: &mut Vec<(String, f64)>) {
        match v {
            Value::Number(n) => {
                if let Some(x) = n.as_f64() {
                    out.push((prefix.to_string(), x));
                }
            }
            Value::Object(m) => {
                for (k, v) in m {
                    walk(&format!("{prefix}.{k}"), v, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let Ok(Value::Object(root)) = serde_json::to_value(p) else {
        return out;
    };
    for key in [
        "aero",
        "propulsion",
        "masses",
        "weight_model",
        "layout",
        "aero_cfd",
    ] {
        if let Some(v) = root.get(key) {
            walk(key, v, &mut out);
        }
    }
    for (key, list) in [
        ("mission", &p.mission_names()),
        ("constraints", &p.constraint_names()),
    ] {
        if let Some(Value::Array(a)) = root.get(key) {
            for (i, v) in a.iter().enumerate() {
                if let Value::Object(m) = v {
                    for (k, v) in m {
                        if k != "name" {
                            walk(&format!("{key}.{}.{k}", list[i]), v, &mut out);
                        }
                    }
                }
            }
        }
    }
    out.push((EMPTY_FRACTION_FACTOR.to_string(), 1.0));
    out
}

trait Names {
    fn mission_names(&self) -> Vec<String>;
    fn constraint_names(&self) -> Vec<String>;
}
impl Names for Project {
    fn mission_names(&self) -> Vec<String> {
        self.mission
            .iter()
            .map(|s| {
                serde_json::to_value(s)
                    .ok()
                    .and_then(|v| v.get("name").and_then(|n| n.as_str().map(str::to_string)))
                    .unwrap_or_default()
            })
            .collect()
    }
    fn constraint_names(&self) -> Vec<String> {
        self.constraints.iter().map(|c| c.name.clone()).collect()
    }
}

/// Plausibility limits so that a wide distribution never produces a non-physical project.
fn default_bound(path: &str, nominal: f64) -> (Option<f64>, Option<f64>) {
    let leaf = path.rsplit('.').next().unwrap_or("");
    let (mut lo, mut hi): (Option<f64>, Option<f64>) = (None, None);
    match path {
        "propulsion.eta" => hi = Some(1.0),
        "masses.fixed_fraction" => {
            lo = Some(0.0);
            hi = Some(0.95);
        }
        "masses.fuel_reserve_factor" => lo = Some(1.0),
        "aero.cl_max_clean" | "aero.cl_max_takeoff" | "aero.cl_max_landing" => {
            hi = Some(acd_core::project::MAX_PLAUSIBLE_CL_MAX)
        }
        _ => {}
    }
    if leaf == "fraction" {
        hi = Some(1.0);
    }
    if leaf == "beta" {
        hi = Some(1.2);
    }
    if nominal > 0.0 {
        // Strictly positive parameters stay positive.
        lo = Some(lo.unwrap_or(0.0).max(1e-6 * nominal));
    } else if nominal < 0.0 {
        hi = Some(hi.unwrap_or(0.0).min(-1e-6 * nominal.abs()));
    }
    (lo, hi)
}

impl Binder {
    pub fn new(base: &Project, inputs: &[InputSpec]) -> Result<Binder, SpecError> {
        let root = serde_json::to_value(base).map_err(|e| SpecError::Invalid(e.to_string()))?;
        let mnames = base.mission_names();
        let cnames = base.constraint_names();
        let mut b = Binder {
            base: base.clone(),
            sections: Vec::new(),
            targets: Vec::new(),
            names: Vec::new(),
            nominal: Vec::new(),
            default_bounds: Vec::new(),
        };
        for inp in inputs {
            let path = inp.name.as_str();
            if path == EMPTY_FRACTION_FACTOR {
                b.targets.push(Target::EmptyFraction);
                b.names.push(path.to_string());
                b.nominal.push(1.0);
                b.default_bounds.push(default_bound(path, 1.0));
                continue;
            }
            let parts: Vec<&str> = path.split('.').collect();
            let unknown = |why: &str| -> Result<(), SpecError> {
                let hints: Vec<String> = available_parameters(base)
                    .into_iter()
                    .map(|(n, _)| n)
                    .filter(|n| {
                        n.split('.').next() == parts.first().copied()
                            || n.ends_with(parts.last().copied().unwrap_or(""))
                    })
                    .take(12)
                    .collect();
                bad(format!(
                    "input '{path}': {why}. Parameters with a similar name: {}",
                    if hints.is_empty() {
                        "none (run `acd uncertainty --list-parameters`)".into()
                    } else {
                        hints.join(", ")
                    }
                ))
            };
            // Segment and constraint names may contain dots ("Mach 1.2"), so match them by prefix.
            let listed = ["mission", "constraints"].iter().find_map(|kind| {
                let names = if *kind == "mission" { &mnames } else { &cnames };
                let tail = path.strip_prefix(&format!("{kind}."))?;
                let hit = names
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| tail.starts_with(&format!("{n}.")))
                    .max_by_key(|(_, n)| n.len())
                    .map(|(i, n)| (i, tail[n.len() + 1..].to_string()))
                    .or_else(|| {
                        let (num, field) = tail.split_once('.')?;
                        let i: usize = num.parse().ok().filter(|&i| i < names.len())?;
                        Some((i, field.to_string()))
                    });
                Some((*kind, hit))
            });
            let owned_rest: Vec<String>;
            let (section, rest): (Section, Vec<&str>) = if let Some((kind, hit)) = listed {
                match hit {
                    Some((i, field)) => {
                        owned_rest = field.split('.').map(str::to_string).collect();
                        (
                            if kind == "mission" {
                                Section::Mission(i)
                            } else {
                                Section::Constraint(i)
                            },
                            owned_rest.iter().map(|s| s.as_str()).collect(),
                        )
                    }
                    None => {
                        unknown(&format!("no {kind} entry matches that name"))?;
                        unreachable!()
                    }
                }
            } else {
                match parts.as_slice() {
                    ["aero", rest @ ..] if !rest.is_empty() => {
                        if base.aero_cfd.is_some() && matches!(rest[0], "cd0" | "k1") {
                            unknown("aero.cd0 and aero.k1 are overridden by [aero_cfd]; use aero_cfd.cd0 / aero_cfd.k1")?;
                        }
                        if base.aero_buildup.is_some() && matches!(rest[0], "cd0" | "k1") {
                            unknown("aero.cd0 and aero.k1 are overridden by [aero_buildup]; perturb the buildup's inputs instead")?;
                        }
                        (Section::Aero, rest.to_vec())
                    }
                    ["aero_cfd", rest @ ..] if !rest.is_empty() && base.aero_cfd.is_some() => {
                        (Section::AeroCfd, rest.to_vec())
                    }
                    ["propulsion", rest @ ..] if !rest.is_empty() => {
                        (Section::Propulsion, rest.to_vec())
                    }
                    ["masses", rest @ ..] if !rest.is_empty() => (Section::Masses, rest.to_vec()),
                    ["weight_model", rest @ ..] if !rest.is_empty() => {
                        (Section::WeightModel, rest.to_vec())
                    }
                    ["layout", rest @ ..] if !rest.is_empty() => (Section::Layout, rest.to_vec()),
                    _ => {
                        unknown("unknown parameter path")?;
                        unreachable!()
                    }
                }
            };
            let sec_val = section_value(&root, &section);
            let Some(sec_val) = sec_val else {
                unknown("that section is not present in the project")?;
                unreachable!()
            };
            let mut cur = &sec_val;
            for k in &rest {
                match cur.get(*k) {
                    Some(v) => cur = v,
                    None => {
                        unknown("that field is not present (or is unset) in the project")?;
                        unreachable!()
                    }
                }
            }
            let Some(nom) = cur.as_f64() else {
                unknown("that field is not a number")?;
                unreachable!()
            };
            if !b.sections.iter().any(|(s, _)| *s == section) {
                b.sections.push((section.clone(), sec_val.clone()));
            }
            b.targets.push(Target::Json {
                section,
                ptr: rest.iter().map(|s| s.to_string()).collect(),
            });
            b.names.push(path.to_string());
            b.nominal.push(nom);
            b.default_bounds.push(default_bound(path, nom));
        }
        Ok(b)
    }

    pub fn dim(&self) -> usize {
        self.names.len()
    }

    pub fn base(&self) -> &Project {
        &self.base
    }

    /// The project with the parameter vector `x` applied.
    pub fn apply(&self, x: &[f64]) -> Option<Perturbed> {
        let mut secs: Vec<(usize, Value)> = Vec::new();
        let mut empty = 1.0;
        for (t, &v) in self.targets.iter().zip(x) {
            if !v.is_finite() {
                return None;
            }
            match t {
                Target::EmptyFraction => empty = v,
                Target::Json { section, ptr } => {
                    let si = self.sections.iter().position(|(s, _)| s == section)?;
                    let pos = match secs.iter().position(|(i, _)| *i == si) {
                        Some(p) => p,
                        None => {
                            secs.push((si, self.sections[si].1.clone()));
                            secs.len() - 1
                        }
                    };
                    let mut cur = &mut secs[pos].1;
                    for k in ptr {
                        cur = cur.get_mut(k.as_str())?;
                    }
                    *cur = serde_json::Number::from_f64(v).map(Value::Number)?;
                }
            }
        }
        let mut p = self.base.clone();
        for (si, v) in secs {
            match &self.sections[si].0 {
                Section::Aero => p.aero = serde_json::from_value::<Aero>(v).ok()?,
                Section::AeroCfd => p.aero_cfd = Some(serde_json::from_value(v).ok()?),
                Section::Propulsion => {
                    p.propulsion = serde_json::from_value::<Propulsion>(v).ok()?
                }
                Section::Masses => p.masses = serde_json::from_value::<Masses>(v).ok()?,
                Section::WeightModel => {
                    p.weight_model = serde_json::from_value::<WeightModel>(v).ok()?
                }
                Section::Layout => p.layout = serde_json::from_value::<Layout>(v).ok()?,
                Section::Mission(i) => p.mission[*i] = serde_json::from_value::<Segment>(v).ok()?,
                Section::Constraint(i) => p.constraints[*i] = serde_json::from_value(v).ok()?,
            }
        }
        Some(Perturbed {
            project: p,
            empty_factor: empty,
        })
    }
}

fn section_value(root: &Value, s: &Section) -> Option<Value> {
    Some(match s {
        Section::Aero => root.get("aero")?.clone(),
        Section::AeroCfd => root.get("aero_cfd")?.clone(),
        Section::Propulsion => root.get("propulsion")?.clone(),
        Section::Masses => root.get("masses")?.clone(),
        Section::WeightModel => root.get("weight_model")?.clone(),
        Section::Layout => root.get("layout")?.clone(),
        Section::Mission(i) => root.get("mission")?.get(*i)?.clone(),
        Section::Constraint(i) => root.get("constraints")?.get(*i)?.clone(),
    })
}

/// Resolved view of one perturbed project, ready for repeated evaluation.
pub struct Prepared<'a> {
    pub p: &'a Project,
    pub aero: Aero,
    pub cons: Vec<acd_core::constraints::Constraint>,
    pub lay: ResolvedLayout,
    pub cap: f64,
    pub cap_driver: Option<String>,
}

impl<'a> Prepared<'a> {
    pub fn new(pp: &'a Perturbed) -> Prepared<'a> {
        let p = &pp.project;
        let res = p.resolve();
        let mut lay = res.layout;
        lay.deltas.empty_weight_factor *= pp.empty_factor;
        let (cap, cap_driver) =
            max_wing_loading(p.method, &res.constraints, &res.aero, &p.propulsion);
        Prepared {
            p,
            aero: res.aero,
            cons: res.constraints,
            lay,
            cap,
            cap_driver,
        }
    }

    /// Required loading at `ws` (None when infeasible there, or above the wing-loading cap)
    /// and the name of the driving constraint.
    pub fn required(&self, ws: f64) -> (Option<f64>, Option<String>) {
        if ws > self.cap {
            return (None, self.cap_driver.clone());
        }
        let b = self.lay.apply_floor(boundary(
            self.p.method,
            &self.cons,
            &self.aero,
            &self.p.propulsion,
            ws,
        ));
        (b.required, b.driver)
    }

    pub fn size(&self, ws: f64, loading: f64) -> Option<Sized> {
        size_with(
            &self.p.masses,
            &self.p.weight_model,
            &self.lay,
            &self.p.mission,
            &self.aero,
            ws,
            loading,
        )
    }

    /// Minimum-objective point along the boundary within `[ws_min, min(ws_max, cap)]`, searched
    /// on `grid` (plus the cap) and refined by golden section. Returns `(ws, loading, sized, driver)`.
    pub fn optimum(&self, grid: &[f64]) -> Option<Optimum> {
        let sw = &self.p.sweep;
        let hi = sw.ws_max.0.min(self.cap);
        if !(hi >= sw.ws_min.0) {
            return None;
        }
        let mut cand: Vec<f64> = grid.iter().copied().filter(|&w| w <= hi).collect();
        if cand.last().is_none_or(|&l| hi - l > 1e-9 * hi) {
            cand.push(hi);
        }
        let obj = self.p.objective;
        let f = |ws: f64| -> f64 {
            match self.required(ws).0 {
                Some(r) => self.size(ws, r).map_or(f64::INFINITY, |s| s.objective(obj)),
                None => f64::INFINITY,
            }
        };
        let vals: Vec<f64> = cand.iter().map(|&w| f(w)).collect();
        let (bi, bv) = vals
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, v)| (i, *v))?;
        if !bv.is_finite() {
            return None;
        }
        let (mut a, mut b) = (
            cand[bi.saturating_sub(1)],
            cand[(bi + 1).min(cand.len() - 1)],
        );
        let gr = 0.618_033_988_749_895;
        let (mut c, mut d) = (b - gr * (b - a), a + gr * (b - a));
        let (mut fc, mut fd) = (f(c), f(d));
        for _ in 0..60 {
            if (b - a) < 1e-7 * b {
                break;
            }
            if fc < fd {
                b = d;
                d = c;
                fd = fc;
                c = b - gr * (b - a);
                fc = f(c);
            } else {
                a = c;
                c = d;
                fc = fd;
                d = a + gr * (b - a);
                fd = f(d);
            }
        }
        let mut ws = 0.5 * (a + b);
        if f(ws) > bv {
            ws = cand[bi];
        }
        let (req, driver) = self.required(ws);
        let req = req?;
        let sized = self.size(ws, req)?;
        // The wing-loading ceiling drives the design when the optimum sits on it.
        let at_cap = self.cap.is_finite() && (ws - self.cap).abs() <= 1e-4 * self.cap;
        let driver = if at_cap {
            self.cap_driver.clone().or(driver)
        } else {
            driver
        };
        Some(Optimum {
            ws,
            loading: req,
            sized,
            driver,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Optimum {
    pub ws: f64,
    pub loading: f64,
    pub sized: Sized,
    pub driver: Option<String>,
}

/// Convenience: the nominal optimum straight from `acd_core::solve` (reference for tests and for
/// the nominal row of reports).
pub fn nominal_solution(p: &Project) -> Solution {
    acd_core::solve_live(p)
}
