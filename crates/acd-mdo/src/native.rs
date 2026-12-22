//! Native (pure Rust) optimizer: no Python, no subprocess. Runs on iOS and is much faster to start.
//!
//! Solves the same problem as `python/acd_mdo` for the core case: design variables `ws` and
//! `loading`, any weighted blend of takeoff / empty / fuel weight, wing area and installed
//! thrust, every constraint of the diagram (all methods and layouts), and the weight closure.
//! Gradients are fourth-order central differences of the engine's own physics (accurate to
//! about 1e-10); the optimizer is `acd_opt::slsqp`.
//!
//! [`unsupported`] says why a run needs the Python engine instead (extra design variables,
//! Pareto and parametric studies, other optimizers).

use crate::MdoError;
use acd_core::atmosphere::G0;
use acd_core::methods::{boundary, max_wing_loading};
use acd_core::sizing::size_with;
use acd_core::Project;
use acd_opt::slsqp::{minimize_with, Eval, Grad, Options, Problem, Status};
use serde_json::{json, Value};
use web_time::Instant;

mod analysis;
mod doe;

const KNOWN: [&str; 7] = [
    "takeoff_weight",
    "empty_weight",
    "fuel_weight",
    "wing_area",
    "installed",
    "cost",
    "x",
];

/// Why this run cannot use the native engine, or `None` when it can.
pub fn unsupported(p: &Project, opts: &Value) -> Option<String> {
    let o = opts.as_object()?;
    let doe_spec = match doe::parse(opts) {
        Ok(s) => s,
        Err(why) => return Some(why),
    };
    let pg = match with_geometry(p, opts) {
        Ok(pg) => pg,
        Err(why) => return Some(why),
    };
    let p = &pg;
    if let Err(why) = loading_bounds(opts) {
        return Some(why);
    }
    if let Some(spec) = &doe_spec {
        match doe::all_dvs(p, opts, spec) {
            Err(why) => return Some(why),
            Ok(d) if spec.method == "sobol" && 2 + d.len() > acd_opt::sobol::MAX_DIM => {
                return Some(format!(
                    "sobol sampling of more than {} variables needs the Python engine",
                    acd_opt::sobol::MAX_DIM
                ))
            }
            Ok(_) => {}
        }
    }
    if let Err(why) = parse_studies(p, opts) {
        return Some(why);
    }
    if let Err(why) = parse_pareto(opts) {
        return Some(why);
    }
    if let Err(why) = parse_dvs(p, opts) {
        return Some(why);
    }
    if let Some(opt) = o.get("optimizer").and_then(Value::as_str) {
        if opt != "SLSQP" {
            return Some(format!("optimizer {opt} needs the Python engine"));
        }
    }
    weights(p, opts).err()
}

/// Wing-geometry design space (`[mdo.geometry]`), carried in the project's `mdo` table so the
/// design variables `geometry.aspect_ratio|sweep|thickness` are ordinary JSON paths.
#[derive(Clone, Debug)]
struct Geometry {
    ar: f64,
    sweep: f64,
    tc: f64,
    ar0: f64,
    sweep0: f64,
    tc0: f64,
    cd0_share: f64,
    kappa: f64,
    ar_exponent: f64,
    xcm: f64,
    wave: bool,
    /// Lifting components of `[aero_buildup]` that take the planform (empty: the default pick).
    wing_components: Vec<String>,
}

const GEOMETRY_KEYS: [&str; 12] = [
    "aspect_ratio",
    "sweep",
    "thickness",
    "ref_aspect_ratio",
    "ref_sweep",
    "ref_thickness",
    "wing_cd0_share",
    "kappa",
    "wave_drag",
    "ar_exponent",
    "xcm",
    "wing_components",
];

/// `project` with `opts.geometry` stored as `mdo.geometry` (validated and defaulted exactly as
/// `normalise_geometry` in the Python engine). Errors say why the run needs OpenMDAO.
fn with_geometry(p: &Project, opts: &Value) -> Result<Project, String> {
    let pg = with_geometry_only(p, opts)?;
    let pg = with_checks(&pg, opts)?;
    let pg = with_cost(&pg, opts)?;
    with_ws_bounds(&pg, opts)
}

/// `[mdo] cost` options replace the project's `[mdo.cost]` table, as `normalise_cost` does in the
/// Python engine (unknown keys, negative numbers and a quantity or engine count below 1 are
/// rejected, which sends the run to the Python engine to report the error).
fn with_cost(p: &Project, opts: &Value) -> Result<Project, String> {
    let Some(raw) = opts.get("cost").filter(|v| !v.is_null()) else {
        return Ok(p.clone());
    };
    let Some(raw) = raw.as_object() else {
        return Err("[mdo.cost] must be a table".into());
    };
    for (k, v) in raw {
        match (k.as_str(), v) {
            ("cargo", _) => {}
            ("wrap_rates", Value::Object(w)) => {
                if w.values().any(|x| !x.as_f64().is_some_and(|x| x >= 0.0)) {
                    return Err("cost wrap_rates must be non-negative numbers".into());
                }
            }
            (_, Value::Number(n)) if n.as_f64().is_some_and(|x| x >= 0.0) => {}
            _ => return Err(format!("cost {k} is not a valid [mdo.cost] value")),
        }
    }
    let n = |k: &str| raw.get(k).and_then(Value::as_f64);
    if n("quantity").is_some_and(|q| q < 1.0) || n("engines").is_some_and(|q| q < 1.0) {
        return Err("cost quantity and engines must be at least 1".into());
    }
    let tv = toml::Value::try_from(raw).map_err(|e| format!("[mdo.cost]: {e}"))?;
    let mut out = p.clone();
    match out
        .mdo
        .get_or_insert_with(|| toml::Value::Table(Default::default()))
    {
        toml::Value::Table(t) => {
            t.insert("cost".into(), tv);
        }
        _ => return Err("[mdo] must be a table".into()),
    }
    out.cost_inputs().map_err(|e| e.to_string())?;
    Ok(out)
}

/// `[mdo] ws_bounds = [lo, hi]` (numbers in N/m2 or strings such as "70 psf") replace the
/// project's `[sweep]` wing-loading range, the range the Python engine scans and bounds W/S to.
fn with_ws_bounds(p: &Project, opts: &Value) -> Result<Project, String> {
    let Some(raw) = opts.get("ws_bounds").filter(|v| !v.is_null()) else {
        return Ok(p.clone());
    };
    let q = |v: &Value| -> Result<f64, String> {
        match v {
            Value::Number(n) => n.as_f64().ok_or_else(|| "ws_bounds must be numbers".into()),
            Value::String(t) => {
                acd_core::units::parse_quantity(t, acd_core::units::Dim::WingLoading)
                    .map_err(|e| format!("ws_bounds: {e}"))
            }
            _ => Err("ws_bounds must be numbers or quantities".into()),
        }
    };
    let Some([lo, hi]) = raw
        .as_array()
        .map(Vec::as_slice)
        .and_then(|a| <&[Value; 2]>::try_from(a).ok())
    else {
        return Err("ws_bounds must be [lower, upper]".into());
    };
    let (lo, hi) = (q(lo)?, q(hi)?);
    if !(lo > 0.0 && hi > lo && hi.is_finite()) {
        return Err("ws_bounds needs 0 < lower < upper".into());
    }
    let mut out = p.clone();
    out.sweep.ws_min = acd_core::units::Qty(lo);
    out.sweep.ws_max = acd_core::units::Qty(hi);
    Ok(out)
}

/// `[mdo] loading_bounds = [lo, hi]` (thrust or power loading, SI) when given.
fn loading_bounds(opts: &Value) -> Result<Option<(f64, f64)>, String> {
    let Some(raw) = opts.get("loading_bounds").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let v: Option<Vec<f64>> = raw
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect());
    match v.as_deref() {
        Some([lo, hi]) if *lo > 0.0 && hi > lo && hi.is_finite() => Ok(Some((*lo, *hi))),
        _ => Err("loading_bounds must be two numbers with 0 < lower < upper".into()),
    }
}

/// Design checks the optimizer treats as constraints (`[mdo.check_constraints]`, off by default):
/// `project` with the selected check names stored as `mdo.check_constraints.checks`, so every
/// rebuilt [`Sizing`] (design variables change the lift coefficients) sees the same selection.
/// Mirrors `normalise_check_constraints` in the Python engine.
fn with_checks(p: &Project, opts: &Value) -> Result<Project, String> {
    let Some(raw) = opts.get("check_constraints").filter(|v| !v.is_null()) else {
        return without_checks(p);
    };
    let Some(raw) = raw.as_object() else {
        return Err("[mdo.check_constraints] must be a table".into());
    };
    if let Some(k) = raw
        .keys()
        .find(|k| !["enabled", "sections", "checks"].contains(&k.as_str()))
    {
        return Err(format!(
            "unsupported field '{k}' in [mdo.check_constraints]"
        ));
    }
    let enabled = match raw.get("enabled") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or("[mdo.check_constraints] enabled must be true or false")?,
    };
    if !enabled {
        return without_checks(p);
    }
    let strings = |k: &str| -> Result<Option<Vec<String>>, String> {
        match raw.get(k) {
            None => Ok(None),
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| {
                    v.as_str().map(str::to_string).ok_or(format!(
                        "[mdo.check_constraints] {k} must be a list of strings"
                    ))
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            Some(_) => Err(format!(
                "[mdo.check_constraints] {k} must be a list of strings"
            )),
        }
    };
    let sections = strings("sections")?.unwrap_or_else(|| vec!["carrier".into()]);
    if let Some(s) = sections
        .iter()
        .find(|s| !CHECK_SECTIONS.contains(&s.as_str()))
    {
        return Err(format!(
            "[mdo.check_constraints] section '{s}' cannot be a constraint (constrainable: {})",
            CHECK_SECTIONS.join(", ")
        ));
    }
    let has = |s: &str| sections.iter().any(|x| x == s);
    let missing = |s: &str, present: bool| {
        if has(s) && !present {
            Err(format!(
                "[mdo.check_constraints] selects section '{s}' but the project has no [{s}] table"
            ))
        } else {
            Ok(())
        }
    };
    missing("carrier", p.carrier.is_some())?;
    missing("stability", p.stability.is_some())?;
    missing("solar", p.solar.is_some())?;
    // Checks each selected section offers with this project's tables.
    let mut available: Vec<&str> = vec![];
    if let (true, Some(c)) = (has("carrier"), &p.carrier) {
        available.extend(
            acd_core::carrier::ws_limits(c, 1.0, 1.0)
                .into_iter()
                .map(|(n, _)| n),
        );
    }
    if has("stability") {
        available.extend(acd_core::stability::CHECK_NAMES);
    }
    if let (true, Some(s)) = (has("solar"), &p.solar) {
        available.extend(
            acd_core::solar::ws_limits(s, 1.0)
                .into_iter()
                .map(|(n, _)| n),
        );
    }
    let chosen = match strings("checks")? {
        Some(list) => {
            for n in &list {
                let Some(sec) = check_section(n) else {
                    return Err(format!(
                        "[mdo.check_constraints] unknown check '{n}' (choose from: {})",
                        all_check_names().join(", ")
                    ));
                };
                if !has(sec) {
                    return Err(format!("[mdo.check_constraints] check '{n}' belongs to section '{sec}', which is not in sections"));
                }
                if !available.contains(&n.as_str()) {
                    return Err(match sec {
                        "solar" => format!("[mdo.check_constraints] check '{n}' has no limit with this [solar] table (mass and wing_area_m2 must be unset: the check follows the sized W/S)"),
                        _ => format!("[mdo.check_constraints] check '{n}' has no limit with this [{sec}] table (a needed input is missing)"),
                    });
                }
            }
            list
        }
        None => available.iter().map(|n| n.to_string()).collect(),
    };
    if chosen.iter().any(|n| check_section(n) == Some("stability")) {
        if let Some(b) = &p.balance {
            if b.fuel_tank.is_empty() {
                return Err("[mdo.check_constraints] [balance] needs at least one [[balance.fuel_tank]] to place the most aft CG".into());
            }
        }
    }
    let mut j = serde_json::to_value(p).map_err(|e| e.to_string())?;
    if !j["mdo"].is_object() {
        j["mdo"] = json!({});
    }
    j["mdo"]["check_constraints"] = json!({ "checks": chosen });
    serde_json::from_value(j).map_err(|e| e.to_string())
}

/// `p` with no selected checks. The `[mdo.check_constraints]` table of the project file is copied
/// into `mdo`, where its `checks` list would otherwise read as a selection although the section is off.
fn without_checks(p: &Project) -> Result<Project, String> {
    let mut j = serde_json::to_value(p).map_err(|e| e.to_string())?;
    if let Some(m) = j["mdo"].as_object_mut() {
        m.remove("check_constraints");
    }
    serde_json::from_value(j).map_err(|e| e.to_string())
}

/// Sections whose checks can be constraints, in the order their rows are listed.
const CHECK_SECTIONS: [&str; 3] = ["carrier", "stability", "solar"];

/// Section a check name belongs to.
fn check_section(n: &str) -> Option<&'static str> {
    if acd_core::carrier::WS_CHECK_NAMES.contains(&n) {
        Some("carrier")
    } else if acd_core::stability::CHECK_NAMES.contains(&n) {
        Some("stability")
    } else if acd_core::solar::WS_CHECK_NAMES.contains(&n) {
        Some("solar")
    } else {
        None
    }
}

fn all_check_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = acd_core::carrier::WS_CHECK_NAMES.to_vec();
    v.extend(acd_core::stability::CHECK_NAMES);
    v.extend(acd_core::solar::WS_CHECK_NAMES);
    v
}

/// Selected check names stored by [`with_checks`].
fn selected_checks(p: &Project) -> Vec<String> {
    p.mdo
        .as_ref()
        .and_then(|m| m.get("check_constraints"))
        .and_then(|c| c.get("checks"))
        .and_then(|c| c.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// `(row label, largest W/S)` of the selected checks at the lift coefficients of `aero`: the
/// W/S ceilings first (`ws_max` is `Some`), then one row per bound of each stability check
/// (`None`: its margin needs the sized design, see [`Sizing::stability_margins`]).
fn check_limits(p: &Project, aero: &acd_core::constraints::Aero) -> Vec<(String, Option<f64>)> {
    let sel = selected_checks(p);
    let mut rows: Vec<(String, Option<f64>)> = vec![];
    if let Some(c) = &p.carrier {
        rows.extend(
            acd_core::carrier::ws_limits(c, aero.cl_max_takeoff, aero.cl_max_landing)
                .into_iter()
                .filter(|(n, _)| sel.iter().any(|v| v == n))
                .map(|(n, w)| (format!("carrier: {n}"), Some(w))),
        );
    }
    if let Some(s) = &p.solar {
        rows.extend(
            acd_core::solar::ws_limits(s, aero.cl_max_clean)
                .into_iter()
                .filter(|(n, _)| sel.iter().any(|v| v == n))
                .map(|(n, w)| (format!("solar: {n}"), Some(w))),
        );
    }
    rows.extend(
        acd_core::stability::check_row_labels(&stability_selection(&sel))
            .into_iter()
            .map(|l| (format!("stability: {l}"), None)),
    );
    rows
}

/// Selected stability checks in the order of `acd_core::stability::CHECK_NAMES`.
fn stability_selection(sel: &[String]) -> Vec<String> {
    acd_core::stability::CHECK_NAMES
        .iter()
        .filter(|n| sel.iter().any(|v| v == *n))
        .map(|n| n.to_string())
        .collect()
}

fn with_geometry_only(p: &Project, opts: &Value) -> Result<Project, String> {
    let Some(raw) = opts.get("geometry").filter(|v| !v.is_null()) else {
        return Ok(p.clone());
    };
    let Some(raw) = raw.as_object() else {
        return Err("[mdo.geometry] must be a table".into());
    };
    if raw.is_empty() {
        return Ok(p.clone());
    }
    if let Some(k) = raw.keys().find(|k| !GEOMETRY_KEYS.contains(&k.as_str())) {
        return Err(format!("unsupported field '{k}' in [mdo.geometry]"));
    }
    let wing_components: Vec<Value> = match raw.get("wing_components") {
        None | Some(Value::Null) => vec![],
        Some(Value::Array(a)) if a.iter().all(Value::is_string) => a.clone(),
        Some(_) => return Err("[mdo.geometry] wing_components must be a list of names".into()),
    };
    if let Some(b) = &p.aero_buildup {
        let lifting: Vec<&str> = b
            .buildup
            .components
            .iter()
            .filter(|c| matches!(c.shape, acd_core::aero_buildup::Shape::Lifting { .. }))
            .map(|c| c.name.as_str())
            .collect();
        if let Some(n) = wing_components
            .iter()
            .filter_map(Value::as_str)
            .find(|n| !lifting.contains(n))
        {
            return Err(format!(
                "geometry.wing_components '{n}' is not a lifting component of [aero_buildup]"
            ));
        }
    }
    let num = |k: &str, d: Option<f64>| -> Result<f64, String> {
        match raw.get(k) {
            Some(v) => v
                .as_f64()
                .ok_or_else(|| format!("[mdo.geometry] {k} must be a number")),
            None => d.ok_or_else(|| format!("[mdo.geometry] needs '{k}'")),
        }
    };
    let ar = num("aspect_ratio", None)?;
    let sweep = num("sweep", Some(0.0))?;
    let tc = num("thickness", Some(0.10))?;
    let g = json!({
        "aspect_ratio": ar, "sweep": sweep, "thickness": tc,
        "ref_aspect_ratio": num("ref_aspect_ratio", Some(ar))?,
        "ref_sweep": num("ref_sweep", Some(sweep))?,
        "ref_thickness": num("ref_thickness", Some(tc))?,
        "wing_cd0_share": num("wing_cd0_share", Some(0.30))?,
        "kappa": num("kappa", Some(0.87))?,
        "ar_exponent": num("ar_exponent", Some(0.5))?,
        "xcm": num("xcm", Some(0.3))?,
        "wave_drag": raw.get("wave_drag").and_then(Value::as_bool).unwrap_or(true),
        "wing_components": wing_components,
    });
    let f = |k: &str| g[k].as_f64().unwrap_or(0.0);
    if !(0.05..=0.95).contains(&f("xcm")) {
        return Err(
            "geometry xcm (chordwise position of maximum thickness) must be in [0.05, 0.95]".into(),
        );
    }
    if f("aspect_ratio") <= 0.0 || f("ref_aspect_ratio") <= 0.0 {
        return Err("geometry aspect_ratio must be positive".into());
    }
    if !(f("thickness") > 0.0
        && f("thickness") < 0.5
        && f("ref_thickness") > 0.0
        && f("ref_thickness") < 0.5)
    {
        return Err("geometry thickness (t/c) must be in (0, 0.5)".into());
    }
    if f("sweep").abs() >= 80.0 || f("ref_sweep").abs() >= 80.0 {
        return Err("geometry sweep must be within +-80 degrees".into());
    }
    if !(0.0..=1.0).contains(&f("wing_cd0_share")) {
        return Err("geometry wing_cd0_share must be in [0, 1]".into());
    }
    let mut j = serde_json::to_value(p).map_err(|e| e.to_string())?;
    if !j["mdo"].is_object() {
        j["mdo"] = json!({});
    }
    j["mdo"]["geometry"] = g;
    serde_json::from_value(j).map_err(|e| e.to_string())
}

fn geometry_of(p: &Project) -> Option<Geometry> {
    let g = p.mdo.as_ref()?.get("geometry")?;
    let f = |k: &str| g.get(k).and_then(|v| v.as_float());
    Some(Geometry {
        ar: f("aspect_ratio")?,
        sweep: f("sweep")?,
        tc: f("thickness")?,
        ar0: f("ref_aspect_ratio")?,
        sweep0: f("ref_sweep")?,
        tc0: f("ref_thickness")?,
        cd0_share: f("wing_cd0_share")?,
        kappa: f("kappa")?,
        ar_exponent: f("ar_exponent")?,
        xcm: f("xcm")?,
        wave: g.get("wave_drag").and_then(|v| v.as_bool()).unwrap_or(true),
        wing_components: g
            .get("wing_components")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|n| n.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// Raymer 6th ed. Eqs. (12.48) and (12.49), p. 444: empirical Oswald efficiency.
fn oswald_efficiency(ar: f64, sweep_deg: f64) -> f64 {
    let lam = sweep_deg.abs();
    let x = 1.0 - 0.045 * ar.powf(0.68);
    let straight = 1.78 * x - 0.64;
    let swept = 4.61 * x * (lam * std::f64::consts::PI / 180.0).cos().powf(0.15) - 3.1;
    let e = if lam >= 30.0 {
        swept
    } else {
        let t = lam / 30.0;
        (1.0 - t) * straight + t * swept
    };
    e.max(0.7) // floor at the low end of Raymer's typical 0.7 to 0.85 (p. 444), as acd-core does
}

impl Geometry {
    /// Scale factors relative to the reference planform (`geometry_scales` in the Python engine).
    fn scales(&self) -> (f64, f64, f64, f64, f64) {
        let rad = std::f64::consts::PI / 180.0;
        let (cs, cs0) = ((self.sweep * rad).cos(), (self.sweep0 * rad).cos());
        let ff = |t: f64, c: f64| (1.0 + 0.6 / self.xcm * t + 100.0 * t.powi(4)) * c.powf(0.28);
        let k1 = self.ar0 * oswald_efficiency(self.ar0, self.sweep0)
            / (self.ar * oswald_efficiency(self.ar, self.sweep));
        let cd0 = (1.0 - self.cd0_share) + self.cd0_share * ff(self.tc, cs) / ff(self.tc0, cs0);
        let wing_mass =
            (self.ar / self.ar0).powf(self.ar_exponent) * (self.tc / self.tc0).powf(-0.4) * cs0
                / cs;
        (cs, k1, cd0, cs / cs0, wing_mass)
    }
}

/// The buildup with the wing components moved to the design planform (`aero_buildup.with_geometry`
/// in the Python engine): thickness ratio, the sweep of maximum thickness following the leading
/// edge, aspect ratio and leading-edge sweep. Default wing components: every lifting component
/// with "wing" in its name, else the first lifting one.
fn buildup_with_geometry(
    b: &acd_core::aero_buildup::AeroBuildupSpec,
    g: &Geometry,
) -> acd_core::aero_buildup::AeroBuildupSpec {
    use acd_core::aero_buildup::Shape;
    let lifting: Vec<&str> = b
        .buildup
        .components
        .iter()
        .filter(|c| matches!(c.shape, Shape::Lifting { .. }))
        .map(|c| c.name.as_str())
        .collect();
    let names: Vec<String> = if !g.wing_components.is_empty() {
        g.wing_components.clone()
    } else {
        let w: Vec<String> = lifting
            .iter()
            .filter(|n| n.to_lowercase().contains("wing"))
            .map(|n| n.to_string())
            .collect();
        if w.is_empty() {
            lifting.iter().take(1).map(|n| n.to_string()).collect()
        } else {
            w
        }
    };
    let mut out = b.clone();
    for c in &mut out.buildup.components {
        if let Shape::Lifting {
            tc,
            sweep_max_t_deg,
            ..
        } = &mut c.shape
        {
            if names.contains(&c.name) {
                *tc = g.tc;
                *sweep_max_t_deg += g.sweep - b.le_sweep_deg;
            }
        }
    }
    out.aspect_ratio = g.ar;
    out.le_sweep_deg = g.sweep;
    out
}

/// Where a design-variable path lives in the project JSON.
fn dv_slot_path(path: &str) -> String {
    if path.starts_with("geometry.") {
        format!("mdo.{path}")
    } else {
        path.to_string()
    }
}

fn weights(p: &Project, opts: &Value) -> Result<Vec<(&'static str, f64)>, String> {
    let spec = match opts.get("objective") {
        Some(v) if !v.is_null() => v.clone(),
        _ => serde_json::to_value(p.objective).map_err(|e| e.to_string())?,
    };
    let pairs: Vec<(String, f64)> = match spec {
        Value::String(s) => vec![(s, 1.0)],
        Value::Object(m) => m
            .into_iter()
            .map(|(k, v)| (k, v.as_f64().unwrap_or(-1.0)))
            .collect(),
        _ => return Err("objective must be a name or a table".into()),
    };
    let mut out = Vec::new();
    for (k, w) in pairs {
        let name = KNOWN[..6]
            .iter()
            .find(|n| **n == k)
            .ok_or(format!("unknown objective '{k}'"))?;
        if w < 0.0 {
            return Err(format!("objective weight for '{k}' must be non-negative"));
        }
        out.push((*name, w));
    }
    if !out.iter().any(|(_, w)| *w > 0.0) {
        return Err("at least one objective weight must be positive".into());
    }
    Ok(out)
}

/// A user design variable: a numeric project parameter (SI) between `lo` and `hi`.
#[derive(Clone, Debug)]
struct Dv {
    path: String,
    lo: f64,
    hi: f64,
    start: f64,
}

fn json_slot<'a>(v: &'a mut Value, path: &str) -> Option<&'a mut Value> {
    let mut cur = v;
    for t in path.split('.') {
        cur = match t.parse::<usize>() {
            Ok(i) if cur.is_array() => cur.get_mut(i)?,
            _ => cur.get_mut(t)?,
        };
    }
    Some(cur)
}

/// Dimension of a project parameter, so bounds can be written with units (`"5000 ft"`).
fn param_dim(path: &str) -> Option<acd_core::units::Dim> {
    use acd_core::units::Dim;
    let parts: Vec<&str> = path.split('.').collect();
    let key = *parts.last()?;
    match (*parts.first()?, key) {
        ("constraints", "altitude" | "distance" | "obstacle_height") => Some(Dim::Length),
        ("constraints", "speed" | "rate" | "ps") => Some(Dim::Speed),
        ("mission", "range" | "altitude") => Some(Dim::Length),
        ("mission", "speed") => Some(Dim::Speed),
        ("mission", "sfc") => Some(Dim::Sfc),
        ("mission", "endurance" | "duration") => Some(Dim::Time),
        ("masses", "payload") => Some(Dim::Mass),
        _ if path == "weight_model.reference_wing_loading" => Some(Dim::WingLoading),
        _ => None,
    }
}

/// A numeric bound, or a string with units for parameters that have a dimension.
/// Starting value of a project parameter by dotted path: a numeric field of the project JSON, or
/// one of the derived values the OpenMDAO engine also exposes: the resolved layout factors
/// (`layout.cd0_factor`, ..., `layout.lift_system_fraction`) and the Mattingly landing-roll
/// fields a constraint leaves at their defaults.
pub(super) fn param_start(base: &mut Value, p: &Project, path: &str) -> Option<f64> {
    if let Some(x) = json_slot(base, &dv_slot_path(path)).and_then(|v| v.as_f64()) {
        return Some(x);
    }
    if let Some(k) = path.strip_prefix("layout.") {
        let r = p.resolve().layout;
        let d = r.deltas;
        return match k {
            "cd0_factor" => Some(d.cd0_factor),
            "k1_factor" => Some(d.k1_factor),
            "cl_max_clean_factor" => Some(d.cl_max_clean_factor),
            "cl_max_takeoff_factor" => Some(d.cl_max_takeoff_factor),
            "cl_max_landing_factor" => Some(d.cl_max_landing_factor),
            "delta_cd0" => Some(d.delta_cd0),
            "fixed_fraction_factor" => Some(d.fixed_fraction_factor),
            "wing_mass_factor" => Some(d.wing_mass_factor),
            "empty_weight_factor" => Some(d.empty_weight_factor),
            "lift_system_fraction" => Some(r.lift_system_fraction),
            _ => None,
        };
    }
    let parts: Vec<&str> = path.split('.').collect();
    if let ["weight_model", k @ ("a" | "b" | "c")] = parts[..] {
        // A class preset stands for its table coefficients (the OpenMDAO engine normalises it so).
        use acd_core::weights::WeightModel;
        return match (&p.weight_model, k) {
            (WeightModel::Raymer { class, .. }, "a") => Some(class.coefficients().1),
            (WeightModel::Raymer { class, .. }, "c") => Some(class.coefficients().2),
            (WeightModel::Fitted { class, .. }, "a") => Some(class.row().a),
            (WeightModel::Fitted { class, .. }, "c") => Some(class.row().c),
            (WeightModel::Roskam { class, .. }, "a") => Some(class.coefficients().0),
            (WeightModel::Roskam { class, .. }, "b") => Some(class.coefficients().1),
            _ => None,
        };
    }
    if let ["constraints", i, k] = parts[..] {
        let i: usize = i.parse().ok()?;
        let ty = base
            .get("constraints")?
            .get(i)?
            .get("type")?
            .as_str()?
            .to_string();
        // Defaults the project file leaves out of a constraint (the serialised form skips them).
        let d = match (ty.as_str(), k) {
            ("takeoff_roll" | "landing_roll" | "hover_floor", "beta") => 1.0,
            ("takeoff_roll" | "landing_roll" | "hover_floor", "cdr") => 0.0,
            ("takeoff_roll" | "landing_roll", "altitude") => 0.0,
            ("takeoff_roll", "liftoff_speed_factor") => 1.2,
            ("takeoff_roll", "mu") => 0.04,
            ("takeoff_roll", "rotation_time") => 1.0,
            ("landing_roll", "touchdown_speed_factor") => 1.15,
            ("landing_roll", "decel_g") => 0.4,
            ("landing_roll", "free_roll_time") => 3.0,
            ("landing_roll", "braking_mu") => 0.4,
            ("landing_roll", "reverse_thrust" | "chute_cd") => 0.0,
            _ => return None,
        };
        return Some(d);
    }
    None
}

/// Turn a class-preset statistical weight model into its `*_custom` form with the class's table
/// coefficients, so that `a`, `b` or `c` can be set; custom models pass through.
fn to_custom_weight_model(v: &mut Value, key: &str) -> Option<()> {
    use acd_core::weights::{FittedClass, RaymerClass, RoskamClass};
    let w = v.get_mut("weight_model")?.as_object_mut()?;
    let kind = w.get("kind")?.as_str()?.to_string();
    match kind.as_str() {
        "raymer" => {
            let class: RaymerClass = serde_json::from_value(w.remove("class")?).ok()?;
            let (_, a, c) = class.coefficients();
            w.insert("kind".into(), json!("raymer_custom"));
            w.insert("a".into(), json!(a));
            w.insert("c".into(), json!(c));
        }
        "fitted" => {
            let class: FittedClass = serde_json::from_value(w.remove("class")?).ok()?;
            let r = class.row();
            w.insert("kind".into(), json!("raymer_custom"));
            w.insert("a".into(), json!(r.a));
            w.insert("c".into(), json!(r.c));
        }
        "roskam" => {
            let class: RoskamClass = serde_json::from_value(w.remove("class")?).ok()?;
            let (a, b) = class.coefficients();
            w.insert("kind".into(), json!("roskam_custom"));
            w.insert("a".into(), json!(a));
            w.insert("b".into(), json!(b));
        }
        _ => {}
    }
    w.contains_key(key).then_some(())
}

/// Set a numeric parameter in the project JSON, adding the key when the parent is an object that
/// does not hold it yet (an unset layout override or landing-roll option).
fn json_set(v: &mut Value, path: &str, x: f64) -> Option<()> {
    if matches!(path, "weight_model.a" | "weight_model.b" | "weight_model.c") {
        to_custom_weight_model(v, path.rsplit('.').next()?)?;
    }
    let (parent, key) = match path.rsplit_once('.') {
        Some((a, b)) => (json_slot(v, a)?, b),
        None => (&mut *v, path),
    };
    match parent {
        Value::Object(m) => {
            m.insert(key.to_string(), json!(x));
            Some(())
        }
        _ => {
            *json_slot(v, path)? = json!(x);
            Some(())
        }
    }
}

fn bound(d: &Value, key: &str, path: &str) -> Result<f64, String> {
    match d.get(key) {
        Some(Value::Number(n)) => n
            .as_f64()
            .ok_or_else(|| format!("design variable '{path}': bad {key}")),
        Some(Value::String(t)) => match param_dim(path) {
            Some(dim) => acd_core::units::parse_quantity(t, dim)
                .map_err(|e| format!("design variable '{path}' {key}: {e}")),
            None => t
                .trim()
                .parse()
                .map_err(|_| format!("design variable '{path}': {key} '{t}' needs a number (this parameter has no unit)")),
        },
        _ => Err(format!("design variable '{path}' needs a {key} bound")),
    }
}

fn parse_dvs(p: &Project, opts: &Value) -> Result<Vec<Dv>, String> {
    let Some(list) = opts.get("design_variables").and_then(Value::as_array) else {
        return Ok(vec![]);
    };
    let mut base = serde_json::to_value(p).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for d in list {
        let path = d
            .get("param")
            .and_then(Value::as_str)
            .ok_or("design variable without a param")?;
        let (lo, hi) = (bound(d, "lower", path)?, bound(d, "upper", path)?);
        if lo >= hi {
            return Err(format!("design variable '{path}' needs lower < upper"));
        }
        let start = param_start(&mut base, p, path).ok_or_else(|| {
            format!("design variable '{path}' is not a numeric project parameter")
        })?;
        out.push(Dv {
            path: path.to_string(),
            lo,
            hi,
            start: start.clamp(lo, hi),
        });
    }
    Ok(out)
}

fn apply_dvs(p: &Project, dvs: &[Dv], z: &[f64]) -> Option<Project> {
    let mut v = serde_json::to_value(p).ok()?;
    for (d, t) in dvs.iter().zip(z) {
        json_set(&mut v, &dv_slot_path(&d.path), d.lo + t * (d.hi - d.lo))?;
    }
    serde_json::from_value(v).ok()
}

struct Sizing<'a> {
    p: &'a Project,
    res: acd_core::project::Resolved,
    w: Vec<(&'static str, f64)>,
    refs: Vec<f64>,
    loading_ref: f64,
    /// Reference wing loading used to scale the variables to O(1) for the solver.
    ws_ref: f64,
    ws_hi: f64,
    ws_cap: f64,
    /// Constraint that sets `ws_cap` (a lift-coefficient or max-loading limit).
    cap_name: Option<String>,
    /// Largest W/S at which every constraint still has a solution (infinite if none stops).
    ws_clamp: f64,
    n_g: usize,
    /// Selected design checks as W/S ceilings (`[mdo.check_constraints]`); their margins come last.
    checks: Vec<(String, Option<f64>)>,
    dvs: Vec<Dv>,
    /// Epsilon constraint for Pareto fronts: objective `.0` (scaled by its reference) must stay below `.1`.
    cap: Option<(usize, f64)>,
    cost_in: acd_core::cost::CostInputs,
    /// `[mdo] loading_bounds` (absolute), when given; else 0.01 to 20 times the starting loading.
    loading_bounds: Option<(f64, f64)>,
    vmax: f64,
    mmax: f64,
    propeller: bool,
}

impl<'a> Sizing<'a> {
    fn build(p: &'a Project, w: Vec<(&'static str, f64)>) -> Result<Sizing<'a>, MdoError> {
        let mut res = p.resolve();
        if let Some(g) = geometry_of(p) {
            let (cs, k1, cd0, cl_max, wing_mass) = g.scales();
            let d = res.layout.deltas;
            let surrogate = p.aero_cfd.as_ref().and_then(|c| c.surrogate.as_ref());
            // The drag model that sees the planform (`effective_aero` in the Python engine): a CFD
            // response surface gives cd0 and k1 directly (and already holds wave drag); a buildup
            // rebuilds its wing components; a plain CFD polar or user polar is scaled analytically.
            let mut scale_polar = true;
            if let Some(sg) = surrogate {
                let x: Vec<f64> = sg
                    .vars
                    .iter()
                    .map(|v| match v.as_str() {
                        "aspect_ratio" => g.ar,
                        "sweep" => g.sweep,
                        "thickness" => g.tc,
                        _ => f64::NAN,
                    })
                    .collect();
                let (c, k) = sg.eval(&x);
                res.aero.cd0 = c * d.cd0_factor + d.delta_cd0;
                res.aero.k1 = k * d.k1_factor;
                scale_polar = false;
            } else if p.aero_cfd.is_none() {
                if let Some(b) = &p.aero_buildup {
                    let pol = buildup_with_geometry(b, &g).polar();
                    res.aero.cd0 = pol.cd0 * d.cd0_factor + d.delta_cd0;
                    res.aero.k1 = pol.k1 * d.k1_factor;
                    scale_polar = false;
                }
            }
            if scale_polar {
                res.aero.cd0 *= cd0;
                res.aero.k1 *= k1;
            }
            res.aero.cl_max_clean *= cl_max;
            res.aero.cl_max_takeoff *= cl_max;
            res.aero.cl_max_landing *= cl_max;
            res.aero.wave =
                (g.wave && surrogate.is_none()).then_some(acd_core::constraints::Wave {
                    kappa: g.kappa,
                    tc: g.tc,
                    cos_sweep: cs,
                });
            res.layout.deltas.wing_mass_factor *= wing_mass;
            // `[structures] use_in_sizing`: the design vector's planform drives the wing box
            // (aspect ratio, quarter-chord sweep, t/c; taper stays the [structures] value) and the
            // gust mean chord, as `structures.with_geometry` in the Python engine.
            if let Some(st) = res.layout.structures.as_mut() {
                st.spec.aspect_ratio = g.ar;
                st.spec.thickness_to_chord = g.tc;
                st.spec.sweep_qc_deg = g.sweep;
                if let Some(l) = st.loads.as_mut() {
                    l.aspect_ratio = Some(g.ar);
                }
            }
        }
        let (mut ws_cap, mut cap_name) =
            max_wing_loading(p.method, &res.constraints, &res.aero, &p.propulsion);
        // Constraints with no solution above some W/S (a lift-coefficient limit such as the turn)
        // are wing-loading limits too: find where they stop and cap W/S there, as OpenMDAO does.
        let mut ws_clamp = f64::INFINITY;
        let top = p.sweep.ws_max.0.min(ws_cap);
        let lo0 = p.sweep.ws_min.0;
        for c in &res.constraints {
            let ok = |w: f64| {
                !matches!(
                    acd_core::methods::evaluate(p.method, c, &res.aero, &p.propulsion, w),
                    acd_core::constraints::Limit::Impossible
                )
            };
            if !ok(lo0) || ok(top) {
                continue;
            }
            let (mut a, mut b) = (lo0, top);
            for _ in 0..200 {
                let m = 0.5 * (a + b);
                if ok(m) {
                    a = m;
                } else {
                    b = m;
                }
            }
            if a < ws_cap {
                ws_cap = a;
                cap_name = Some(c.name.clone());
            }
            ws_clamp = ws_clamp.min(a);
        }
        let checks = check_limits(p, &res.aero);
        Ok(Sizing {
            p,
            res,
            w,
            refs: vec![],
            loading_ref: 1.0,
            ws_ref: 1.0,
            ws_hi: p.sweep.ws_max.0.min(ws_cap).max(p.sweep.ws_min.0 * 1.0001),
            ws_cap,
            cap_name,
            ws_clamp,
            n_g: 0,
            checks,
            dvs: vec![],
            cap: None,
            cost_in: p
                .cost_inputs()
                .map_err(|e| MdoError::Options(e.to_string()))?,
            loading_bounds: None,
            vmax: acd_core::cost::max_speed_kmh(&p.constraints),
            mmax: acd_core::cost::max_mach(&p.constraints),
            propeller: p.propulsion.is_propeller(),
        })
    }
}

struct Point {
    values: Vec<f64>,
    margins: Vec<f64>,
    ok: bool,
}

impl Sizing<'_> {
    fn raw(&self, ws: f64, loading: f64) -> Option<(acd_core::sizing::Sized, Vec<Option<f64>>)> {
        let p = self.p;
        let r = &self.res;
        let b = r.layout.apply_floor(boundary(
            p.method,
            &r.constraints,
            &r.aero,
            &p.propulsion,
            ws,
        ));
        let s = size_with(
            &p.masses,
            &p.weight_model,
            &r.layout,
            &p.mission,
            &r.aero,
            ws,
            loading,
        )?;
        Some((s, b.per_constraint.into_iter().map(|(_, v)| v).collect()))
    }

    fn point(&self, ws: f64, loading: f64) -> Point {
        let mut margins = Vec::with_capacity(self.n_g);
        let r = &self.res;
        let p = self.p;
        let b = r.layout.apply_floor(boundary(
            p.method,
            &r.constraints,
            &r.aero,
            &p.propulsion,
            ws.min(self.ws_clamp),
        ));
        for (_, v) in &b.per_constraint {
            margins.push(match v {
                Some(req) => (req - loading) / self.loading_ref,
                None => 1.0,
            });
        }
        margins.push(if self.ws_cap.is_finite() {
            ws / self.ws_cap - 1.0
        } else {
            -1.0
        });
        let sized = size_with(
            &p.masses,
            &p.weight_model,
            &r.layout,
            &p.mission,
            &r.aero,
            ws,
            loading,
        );
        let (values, ok) = match &sized {
            Some(s) => (self.objective_values(s, ws, loading), true),
            None => (vec![0.0; self.w.len()], false),
        };
        margins.push(if ok { -1.0 } else { 1.0 });
        if let Some((i, eps)) = self.cap {
            margins.push(if ok {
                values[i] / self.refs[i] - eps
            } else {
                1.0
            });
        }
        // Selected design checks, last so the indices above are unchanged: `W/S / ws_max - 1`,
        // the form of the wing-loading cap.
        for (_, ws_max) in &self.checks {
            if let Some(ws_max) = ws_max {
                margins.push(ws / ws_max - 1.0);
            }
        }
        // Stability checks need the sized masses; an analysis failure counts as infeasible.
        let n_stab = self.checks.iter().filter(|(_, w)| w.is_none()).count();
        if n_stab > 0 {
            match sized.as_ref().and_then(|s| self.stability_margins(s, ws)) {
                Some(m) if m.len() == n_stab => margins.extend(m),
                _ => margins.extend(std::iter::repeat_n(1.0, n_stab)),
            }
        }
        Point {
            values,
            margins,
            ok,
        }
    }

    /// Margins of the selected stability checks at the sized design: the tail and CG layout of
    /// `[stability]` and `[balance]` with the wing area `W0 g / (W/S)`, and the aspect ratio and
    /// sweep of the design variables when `[mdo.geometry]` moves them
    /// (`acd_core::stability::check_margins`).
    fn stability_margins(&self, s: &acd_core::sizing::Sized, ws: f64) -> Option<Vec<f64>> {
        let p = self.p;
        let mut st = p.stability.clone()?;
        if let Some(g) = geometry_of(p) {
            st.aspect_ratio = g.ar;
            st.sweep_quarter_deg = g.sweep;
        }
        let sel = stability_selection(&selected_checks(p));
        let m = acd_core::stability::SizedMasses {
            empty_kg: s.empty,
            payload_kg: s.payload,
            fuel_kg: s.fuel,
            fuel_reserve_factor: p.masses.fuel_reserve_factor,
            cl_max_landing: self.res.aero.cl_max_landing,
        };
        acd_core::stability::check_margins(&st, p.balance.as_ref(), &m, s.w0 * G0 / ws, &sel).ok()
    }

    fn objective_values(&self, s: &acd_core::sizing::Sized, ws: f64, loading: f64) -> Vec<f64> {
        self.w
            .iter()
            .map(|(k, _)| match *k {
                "takeoff_weight" => s.w0,
                "empty_weight" => s.empty,
                "fuel_weight" => s.fuel,
                "wing_area" => s.w0 * G0 / ws,
                "cost" => {
                    acd_core::cost::estimate(
                        &self.cost_in,
                        s.empty,
                        self.vmax,
                        self.mmax,
                        loading * s.w0 * G0,
                        self.propeller,
                    )
                    .per_aircraft
                }
                _ => loading * s.w0 * G0,
            })
            .collect()
    }

    fn blend(&self, values: &[f64]) -> f64 {
        self.w
            .iter()
            .zip(values)
            .zip(&self.refs)
            .map(|(((_, w), v), r)| w * v / r)
            .sum()
    }

    fn eval_all(&self, x: &[f64]) -> Vec<f64> {
        if self.dvs.is_empty() {
            return self.eval_xy(x[0], x[1]);
        }
        let bad = || {
            let mut v = vec![10.0];
            v.extend(vec![1.0; self.n_g]);
            v
        };
        let Some(p2) = apply_dvs(self.p, &self.dvs, &x[2..]) else {
            return bad();
        };
        let Ok(mut inner) = Sizing::build(&p2, self.w.clone()) else {
            return bad();
        };
        inner.refs = self.refs.clone();
        inner.loading_ref = self.loading_ref;
        inner.ws_ref = self.ws_ref;
        inner.n_g = self.n_g;
        inner.cap = self.cap;
        inner.eval_xy(x[0], x[1])
    }

    fn eval_xy(&self, ws: f64, loading: f64) -> Vec<f64> {
        let pt = self.point(ws, loading);
        let f = if pt.ok { self.blend(&pt.values) } else { 10.0 };
        let mut v = vec![f];
        v.extend(pt.margins);
        v
    }
}

impl Problem for Sizing<'_> {
    fn n(&self) -> usize {
        2 + self.dvs.len()
    }
    fn n_ineq(&self) -> usize {
        self.n_g
    }
    fn bounds(&self) -> (Vec<f64>, Vec<f64>) {
        let k = self.dvs.len();
        let (l_lo, l_hi) = self
            .loading_bounds
            .unwrap_or((0.01 * self.loading_ref, 20.0 * self.loading_ref));
        let mut lo = vec![self.p.sweep.ws_min.0, l_lo];
        // With design variables the wing-loading cap moves with the planform (a lower sweep raises
        // CLmax and the stall limit), so the cap stays a constraint and only the sweep range
        // bounds W/S; a bound frozen at the starting planform's cap would pin the design there.
        let ws_top = if self.dvs.is_empty() {
            self.ws_hi
        } else {
            self.p.sweep.ws_max.0
        };
        let mut hi = vec![ws_top, l_hi];
        lo.extend(vec![0.0; k]);
        hi.extend(vec![1.0; k]);
        (lo, hi)
    }
    fn eval(&mut self, x: &[f64]) -> Eval {
        let v = self.eval_all(x);
        Eval {
            f: v[0],
            g: v[1..].to_vec(),
            h: vec![],
        }
    }
    fn grad(&mut self, x: &[f64]) -> Grad {
        let this: &Sizing = self;
        let j = acd_opt::fd::jacobian(|x: &[f64]| this.eval_all(x), x, 2e-5);
        Grad {
            df: j[0].clone(),
            dg: j[1..].to_vec(),
            dh: vec![],
        }
    }
}

/// Presents a [`Sizing`] problem to the solver with `ws` and `loading` scaled to O(1), so one
/// quadratic model suits all variables (W/S is in the thousands of N/m2, loading below 2).
struct Scaled<'s, 'a> {
    inner: &'s mut Sizing<'a>,
    sc: Vec<f64>,
}

impl Problem for Scaled<'_, '_> {
    fn n(&self) -> usize {
        self.inner.n()
    }
    fn n_ineq(&self) -> usize {
        self.inner.n_ineq()
    }
    fn bounds(&self) -> (Vec<f64>, Vec<f64>) {
        let (lo, hi) = self.inner.bounds();
        (
            lo.iter().zip(&self.sc).map(|(v, s)| v / s).collect(),
            hi.iter().zip(&self.sc).map(|(v, s)| v / s).collect(),
        )
    }
    fn eval(&mut self, y: &[f64]) -> Eval {
        let x: Vec<f64> = y.iter().zip(&self.sc).map(|(v, s)| v * s).collect();
        self.inner.eval(&x)
    }
    fn grad(&mut self, y: &[f64]) -> Grad {
        let x: Vec<f64> = y.iter().zip(&self.sc).map(|(v, s)| v * s).collect();
        let mut g = self.inner.grad(&x);
        let scale = |row: &mut Vec<f64>| row.iter_mut().zip(&self.sc).for_each(|(v, s)| *v *= s);
        scale(&mut g.df);
        g.dg.iter_mut().for_each(scale);
        g.dh.iter_mut().for_each(scale);
        g
    }
}

/// [`minimize_with`] on a scaled view; `x0` and the callback use physical units.
fn minimize_scaled(
    prob: &mut Sizing,
    x0: &[f64],
    options: &Options,
    cb: &mut acd_opt::slsqp::IterCallback,
) -> acd_opt::Outcome {
    let mut sc = vec![1.0; x0.len()];
    sc[0] = prob.ws_ref;
    sc[1] = prob.loading_ref;
    let y0: Vec<f64> = x0.iter().zip(&sc).map(|(v, s)| v / s).collect();
    let sc2 = sc.clone();
    let mut sp = Scaled { inner: prob, sc };
    let mut out = minimize_with(&mut sp, &y0, options, &mut |it, y, f, v| {
        let x: Vec<f64> = y.iter().zip(&sc2).map(|(a, s)| a * s).collect();
        cb(it, &x, f, v)
    });
    out.x = out.x.iter().zip(&sc2).map(|(a, s)| a * s).collect();
    out
}

/// Run the native optimizer. `opts` is the `[mdo]` table (JSON). Errors with
/// [`MdoError::Options`] if the run needs the Python engine (see [`unsupported`]).
pub fn run_native(
    p: &Project,
    opts: &Value,
    mut progress: Option<&mut dyn FnMut(usize, f64, f64, f64) -> bool>,
) -> Result<Value, MdoError> {
    if let Some(why) = unsupported(p, opts) {
        return Err(MdoError::Options(why));
    }
    let t0 = Instant::now();
    let pg = with_geometry(p, opts).map_err(MdoError::Options)?;
    let p = &pg;
    let w = weights(p, opts).map_err(MdoError::Options)?;
    let dvs = parse_dvs(p, opts).map_err(MdoError::Options)?;
    let t_start: Vec<f64> = dvs
        .iter()
        .map(|d| (d.start - d.lo) / (d.hi - d.lo))
        .collect();
    let p0 = apply_dvs(p, &dvs, &t_start).ok_or_else(|| {
        MdoError::Options("could not apply the design variables to the project".into())
    })?;
    let p = &p0;
    let mut prob = Sizing::build(p, w)?;
    prob.dvs = dvs.clone();
    prob.loading_bounds = loading_bounds(opts).map_err(MdoError::Options)?;
    let (lo, hi) = (p.sweep.ws_min.0, prob.ws_hi);
    // Starting point: best sized design on the constraint envelope (200-point scan).
    let mut best: Option<(f64, f64, f64)> = None;
    let mut scan: Vec<(f64, f64)> = Vec::new();
    let mut first: Option<Vec<f64>> = None;
    let blend_raw = |pr: &Sizing, vals: &[f64], refs: &[f64]| -> f64 {
        pr.w.iter()
            .zip(vals)
            .zip(refs)
            .map(|(((_, w), v), r)| w * v / r)
            .sum()
    };
    for i in 0..200 {
        let ws = lo + (hi - lo) * i as f64 / 199.0;
        let r = &prob.res;
        let b = r.layout.apply_floor(boundary(
            p.method,
            &r.constraints,
            &r.aero,
            &p.propulsion,
            ws,
        ));
        let Some(req) = b.required else { continue };
        let Some(s) = size_with(
            &p.masses,
            &p.weight_model,
            &r.layout,
            &p.mission,
            &r.aero,
            ws,
            req,
        ) else {
            continue;
        };
        let vals = prob.objective_values(&s, ws, req);
        let refs = first
            .get_or_insert_with(|| vals.iter().map(|v| v.abs().max(1e-12)).collect())
            .clone();
        let f = blend_raw(&prob, &vals, &refs);
        scan.push((ws, req));
        if best.is_none_or(|(_, _, bf)| f < bf) {
            best = Some((ws, req, f));
        }
    }
    let (ws0, l0, _) = best.ok_or_else(|| MdoError::Engine("no feasible point on the constraint envelope; the requirements cannot all be met with this weight model".into()))?;
    let (s0, _) = prob
        .raw(ws0, l0)
        .ok_or_else(|| MdoError::Engine("weight closure diverged at the starting point".into()))?;
    prob.refs = prob
        .objective_values(&s0, ws0, l0)
        .iter()
        .map(|v| v.abs().max(1e-12))
        .collect();
    prob.loading_ref = l0.max(1e-9);
    prob.ws_ref = ws0;
    prob.n_g = prob.point(ws0, l0).margins.len();
    let tol = opts
        .get("tol")
        .and_then(Value::as_f64)
        .unwrap_or(1e-10)
        .max(1e-12);
    let maxiter = opts.get("maxiter").and_then(Value::as_u64).unwrap_or(300) as usize;
    let options = Options {
        max_iter: maxiter,
        tol: tol.max(1e-9),
        verbose: false,
    };
    let mut cancelled = false;
    // The main start, then `multistart` more spread along the feasible envelope.
    let extra = opts.get("multistart").and_then(Value::as_u64).unwrap_or(0) as usize;
    let mut starts = vec![(ws0, l0)];
    for k in 0..extra.min(scan.len().saturating_sub(1)) {
        let i = (k * 2 + 1) * scan.len() / (2 * extra.min(scan.len()));
        starts.push(scan[i.min(scan.len() - 1)]);
    }
    let mut best_out: Option<acd_opt::Outcome> = None;
    let mut starts_run = 0;
    for (w, l) in starts {
        let mut x0 = vec![w, l];
        x0.extend(&t_start);
        let o = minimize_scaled(&mut prob, &x0, &options, &mut |it, x, f, _| {
            let keep = progress.as_mut().is_none_or(|cb| cb(it, f, x[0], x[1]));
            cancelled |= !keep;
            keep
        });
        if cancelled {
            return Err(MdoError::Cancelled);
        }
        starts_run += 1;
        let better = match &best_out {
            None => true,
            Some(b) => (o.violation < 1e-6) && (b.violation >= 1e-6 || o.f < b.f),
        };
        if better {
            best_out = Some(o);
        }
    }
    let out = best_out.expect("at least one start");
    let studies = parse_studies(p, opts).map_err(MdoError::Options)?;
    let study_out = if studies.is_empty() {
        None
    } else {
        Some(study_rows(
            &prob,
            &studies,
            &t_start,
            &out.x,
            &options,
            doe::parse(opts)
                .map_err(MdoError::Options)?
                .as_ref()
                .map(|d| (d, opts.get("seed").and_then(Value::as_u64).unwrap_or(0))),
            &mut progress,
        )?)
    };
    let front = match parse_pareto(opts).map_err(MdoError::Options)? {
        Some(spec) => Some((
            spec,
            pareto_front(
                p,
                &dvs,
                &t_start,
                spec,
                &options,
                (out.x[0], out.x[1]),
                &mut progress,
            )?,
        )),
        None => None,
    };
    let doe_out = match doe::parse(opts).map_err(MdoError::Options)? {
        Some(spec) => {
            let all = doe::all_dvs(p, opts, &spec).map_err(MdoError::Options)?;
            let seed = opts.get("seed").and_then(Value::as_u64).unwrap_or(0);
            Some(doe::run(&prob, &spec, &all, seed, None, &mut progress)?)
        }
        None => None,
    };
    // Report on the project with the optimal design variables applied.
    let p_final = apply_dvs(p, &dvs, &out.x[2..])
        .ok_or_else(|| MdoError::Engine("could not apply the optimal design variables".into()))?;
    let p = &p_final;
    let mut fin = Sizing::build(p, prob.w.clone())?;
    fin.refs = prob.refs.clone();
    fin.loading_ref = prob.loading_ref;
    fin.ws_ref = prob.ws_ref;
    let solved = std::mem::replace(&mut prob, fin);
    let prob = &prob;
    let cap_driver = solved.cap_name.clone();
    let dv_out: Vec<Value> = dvs
        .iter()
        .zip(&out.x[2..])
        .map(|(d, t)| json!({"param": d.path, "value": d.lo + t * (d.hi - d.lo), "lower": d.lo, "upper": d.hi, "at_bound": *t < 1e-6 || *t > 1.0 - 1e-6}))
        .collect();
    let (ws, loading) = (out.x[0], out.x[1]);
    let (s, per) = prob
        .raw(ws, loading)
        .ok_or_else(|| MdoError::Engine("weight closure diverged at the optimum".into()))?;
    let vals = prob.objective_values(&s, ws, loading);
    let objective = prob.blend(&vals);
    let (names, required): (Vec<String>, Vec<Option<f64>>) = {
        let r = &prob.res;
        let b = r.layout.apply_floor(boundary(
            p.method,
            &r.constraints,
            &r.aero,
            &p.propulsion,
            ws,
        ));
        b.per_constraint.into_iter().unzip()
    };
    let want = |k: &str| opts.get(k).and_then(Value::as_bool).unwrap_or(true);
    let ana = analysis::analyse(&analysis::Inputs {
        prob: &solved,
        x: &out.x,
        g: &out.g,
        names: &names,
        ws_cap: solved.ws_cap,
        cap_driver: cap_driver.clone(),
        required: &required,
        sensitivities: want("sensitivities"),
        check: want("check_totals"),
    });
    let mut active = Vec::new();
    for (i, n) in names.iter().enumerate() {
        if out.g[i] > -1e-6 {
            active.push(json!({"name": n, "kind": "loading", "multiplier": out.lambda_g[i] / prob.loading_ref}));
        }
    }
    let k = names.len();
    if out.g[k] > -1e-6 {
        active.push(json!({"name": cap_driver.clone().unwrap_or_else(|| "wing loading".into()), "kind": "max_wing_loading", "multiplier": out.lambda_g[k]}));
    }
    let first_check = solved.n_g - solved.checks.len();
    for (c, (name, _)) in solved.checks.iter().enumerate() {
        if out.g[first_check + c] > -1e-6 {
            active.push(
                json!({"name": name, "kind": "check", "multiplier": out.lambda_g[first_check + c]}),
            );
        }
    }
    let feasible = out.violation < 1e-6;
    let status = if feasible && out.status == Status::Converged && ana.kkt_satisfied {
        "optimal"
    } else if feasible {
        "feasible"
    } else {
        "infeasible"
    };
    let _ = per;
    let mut design = json!({
        "ws": ws, "loading": loading, "w0": s.w0, "empty": s.empty, "fuel": s.fuel, "wing": s.wing,
        "engine": s.engine, "fixed": s.fixed, "lift_system": s.lift_system,
        "wing_area": s.w0 * G0 / ws, "installed": loading * s.w0 * G0, "objective": objective * 1.0,
    });
    if let Some(g) = geometry_of(p) {
        let wing_area = s.w0 * G0 / ws;
        design["geometry"] = json!({
            "aspect_ratio": g.ar, "sweep": g.sweep, "thickness": g.tc,
            "wing_area": wing_area, "span": (g.ar * wing_area).sqrt(),
            "cd0": prob.res.aero.cd0, "k1": prob.res.aero.k1,
            "cl_max_clean": prob.res.aero.cl_max_clean,
            "wing_mass_factor": prob.res.layout.deltas.wing_mass_factor,
        });
    }
    let secs = t0.elapsed().as_secs_f64();
    let mut result = json!({
        "engine": "native",
        "status": status,
        "optimizer": "SLSQP (native Rust)",
        "design": design,
        "objective": {"blend": objective, "values": prob.w.iter().zip(&vals).map(|((k, w), v)| json!({"name": k, "weight": w, "value": v})).collect::<Vec<_>>()},
        "active": active,
        "constraints": ana.constraints,
        "kkt": ana.kkt,
        "objective_scale": ana.objective_scale,
        "loading_ref": prob.loading_ref,
        "axis_label": if prob.propeller { "P/W (W/N)" } else { "T/W" },
        "sensitivities": ana.sensitivities.unwrap_or(json!([])),
        "parametric": study_out,
        "doe": doe_out,
        "pareto": front.map(|((a, b, _), pts)| json!({"objectives": [a, b], "points": pts})),
        "design_variables": dv_out,
        "iterations": out.iterations,
        "starts": starts_run,
        "evaluations": out.n_eval,
        "history": out.history,
        "seconds": secs,
        "summary_text": format!(
            "native SLSQP: {status} after {} iterations ({:.0} ms)\n  W/S = {ws:.2} N/m2, loading = {loading:.4}, W0 = {:.1} kg, wing area = {:.2} m2",
            out.iterations, secs * 1e3, s.w0, s.w0 * G0 / ws
        ),
    });
    if let Some(d) = ana.derivative_check {
        result["derivative_check"] = d;
    }
    Ok(result)
}

fn parse_pareto(opts: &Value) -> Result<Option<(&'static str, &'static str, usize)>, String> {
    let Some(p) = opts.get("pareto").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    if p.as_object().is_some_and(|m| m.is_empty()) {
        return Ok(None);
    }
    let names: Vec<&str> = p
        .get("objectives")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let pick = |n: &str| KNOWN[..6].iter().find(|k| **k == n).copied();
    match names.as_slice() {
        [a, b] if a != b => match (pick(a), pick(b)) {
            (Some(a), Some(b)) => {
                let n = p
                    .get("points")
                    .and_then(Value::as_u64)
                    .unwrap_or(11)
                    .clamp(2, 200) as usize;
                Ok(Some((a, b, n)))
            }
            _ => Err("pareto.objectives must be two known objective names".into()),
        },
        _ => Err("pareto.objectives must be two different objective names".into()),
    }
}

impl Sizing<'_> {
    /// Objective values at a full design vector `x` (None if the closure diverges).
    fn values_at(&self, x: &[f64]) -> Option<Vec<f64>> {
        let (ws, loading) = (x[0], x[1]);
        if self.dvs.is_empty() {
            let (s, _) = self.raw(ws, loading)?;
            return Some(self.objective_values(&s, ws, loading));
        }
        let p2 = apply_dvs(self.p, &self.dvs, &x[2..])?;
        let inner = Sizing::build(&p2, self.w.clone()).ok()?;
        let (s, _) = inner.raw(ws, loading)?;
        Some(inner.objective_values(&s, ws, loading))
    }
}

/// Epsilon-constraint Pareto front between objectives `a` and `b`, matching the OpenMDAO engine:
/// minimise `a` subject to `b <= eps`, with `eps` stepping from the best-`a` design's `b` down to the best `b`.
#[allow(clippy::too_many_arguments)]
fn pareto_front(
    p: &Project,
    dvs: &[Dv],
    t_start: &[f64],
    (a, b, n): (&'static str, &'static str, usize),
    options: &Options,
    start: (f64, f64),
    progress: &mut Option<&mut dyn FnMut(usize, f64, f64, f64) -> bool>,
) -> Result<Vec<Value>, MdoError> {
    let mut pp = Sizing::build(p, vec![(a, 1.0), (b, 0.0)])?;
    pp.dvs = dvs.to_vec();
    let (s0, _) = pp
        .raw(start.0, start.1)
        .ok_or_else(|| MdoError::Engine("weight closure diverged at the Pareto start".into()))?;
    pp.refs = pp
        .objective_values(&s0, start.0, start.1)
        .iter()
        .map(|v| v.abs().max(1e-12))
        .collect();
    pp.loading_ref = start.1.max(1e-9);
    pp.ws_ref = start.0;
    pp.n_g = pp.point(start.0, start.1).margins.len();
    let mut x0 = vec![start.0, start.1];
    x0.extend(t_start);
    let cancelled = std::cell::Cell::new(false);
    let mut run = |pp: &mut Sizing, x0: &[f64]| {
        let o = minimize_scaled(pp, x0, options, &mut |it, x, f, _| {
            let keep = progress.as_mut().is_none_or(|cb| cb(it, f, x[0], x[1]));
            if !keep {
                cancelled.set(true);
            }
            keep
        });
        (o.x.clone(), o.violation < 1e-6)
    };
    let (xa, _) = run(&mut pp, &x0);
    let b_hi = pp
        .values_at(&xa)
        .ok_or_else(|| MdoError::Engine("Pareto end point failed".into()))?[1];
    pp.w = vec![(a, 0.0), (b, 1.0)];
    let (xb, _) = run(&mut pp, &x0);
    let b_lo = pp
        .values_at(&xb)
        .ok_or_else(|| MdoError::Engine("Pareto end point failed".into()))?[1];
    pp.w = vec![(a, 1.0), (b, 0.0)];
    pp.n_g += 1;
    let mut front = Vec::new();
    let mut x = xa;
    for k in 0..n {
        let eps = b_hi + (b_lo - b_hi) * k as f64 / (n - 1) as f64;
        pp.cap = Some((1, eps / pp.refs[1]));
        let (xn, ok) = run(&mut pp, &x);
        if cancelled.get() {
            return Err(MdoError::Cancelled);
        }
        let v = pp.values_at(&xn);
        let feasible = ok && v.as_ref().is_some_and(|v| v[1] <= eps * (1.0 + 1e-6));
        front.push(json!({
            "epsilon": eps, a: v.as_ref().map(|v| v[0]), b: v.as_ref().map(|v| v[1]),
            "ws": xn[0], "loading": xn[1], "feasible": feasible, "success": ok,
        }));
        x = xn;
    }
    if cancelled.get() {
        return Err(MdoError::Cancelled);
    }
    Ok(front)
}

/// One parametric study: re-optimise for each value of a numeric project parameter.
struct Study {
    path: String,
    values: Vec<f64>,
}

fn parse_studies(p: &Project, opts: &Value) -> Result<Vec<Study>, String> {
    let Some(list) = opts.get("parametric").and_then(Value::as_array) else {
        return Ok(vec![]);
    };
    let mut base = serde_json::to_value(p).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for s in list {
        let path = s
            .get("param")
            .and_then(Value::as_str)
            .ok_or("parametric study without a param")?;
        if param_start(&mut base, p, path).is_none() {
            return Err(format!(
                "parametric parameter '{path}' is not a numeric project parameter"
            ));
        }
        let num = |k: &str| s.get(k).and_then(Value::as_f64);
        let values: Vec<f64> = if let Some(a) = s.get("values").and_then(Value::as_array) {
            a.iter()
                .map(|x| match x {
                    Value::Number(n) => n.as_f64().ok_or_else(|| format!("parametric value for '{path}' is not a number")),
                    Value::String(t) => match param_dim(path) {
                        Some(dim) => acd_core::units::parse_quantity(t, dim)
                            .map_err(|e| format!("parametric value for '{path}': {e}")),
                        None => t.trim().parse().map_err(|_| {
                            format!("parametric value '{t}' for '{path}' needs a number (this parameter has no unit)")
                        }),
                    },
                    _ => Err(format!("parametric values for '{path}' must be numbers or quantities")),
                })
                .collect::<Result<Vec<f64>, String>>()?
        } else if let (Some(lo), Some(hi)) = (num("lower"), num("upper")) {
            let n = s
                .get("points")
                .and_then(Value::as_u64)
                .unwrap_or(9)
                .clamp(2, 200) as usize;
            (0..n)
                .map(|i| lo + (hi - lo) * i as f64 / (n - 1) as f64)
                .collect()
        } else {
            return Err(format!(
                "parametric study of '{path}' needs numeric values or bounds"
            ));
        };
        out.push(Study {
            path: path.to_string(),
            values,
        });
    }
    Ok(out)
}

fn set_param(p: &Project, path: &str, v: f64) -> Option<Project> {
    let mut j = serde_json::to_value(p).ok()?;
    json_set(&mut j, &dv_slot_path(path), v)?;
    serde_json::from_value(j).ok()
}

/// Re-optimise `base` (same objective, variables and scaling) on a project with one parameter changed.
fn study_rows(
    base: &Sizing,
    studies: &[Study],
    t_start: &[f64],
    x_opt: &[f64],
    options: &Options,
    doe: Option<(&doe::Spec, u64)>,
    progress: &mut Option<&mut dyn FnMut(usize, f64, f64, f64) -> bool>,
) -> Result<Vec<Value>, MdoError> {
    let mut out = Vec::new();
    for st in studies {
        let mut rows = Vec::new();
        for &v in &st.values {
            let Some(pv) = set_param(base.p, &st.path, v) else {
                return Err(MdoError::Engine(format!("could not set {} = {v}", st.path)));
            };
            let mut pr = Sizing::build(&pv, base.w.clone())?;
            pr.dvs = base.dvs.clone();
            pr.refs = base.refs.clone();
            pr.loading_ref = base.loading_ref;
            pr.ws_ref = base.ws_ref;
            pr.n_g = base.n_g;
            let o = minimize_scaled(&mut pr, x_opt, options, &mut |it, x, f, _| {
                progress.as_mut().is_none_or(|cb| cb(it, f, x[0], x[1]))
            });
            let vals = pr.values_at(&o.x);
            let names: Vec<String> = {
                let r = &pr.res;
                r.layout
                    .apply_floor(boundary(
                        pv.method,
                        &r.constraints,
                        &r.aero,
                        &pv.propulsion,
                        o.x[0],
                    ))
                    .per_constraint
                    .into_iter()
                    .map(|(n, _)| n)
                    .collect()
            };
            let active: Vec<&String> = names
                .iter()
                .enumerate()
                .filter(|(i, _)| o.g.get(*i).is_some_and(|g| *g > -1e-6))
                .map(|(_, n)| n)
                .collect();
            let feasible = o.violation < 1e-6;
            let w0 = pr.raw(o.x[0], o.x[1]).map(|(s, _)| s.w0);
            // Design-space sampling at every parametric value (wing loading and loading only):
            // how much of the space is feasible, and the best sample there. The sampled box is
            // the baseline's at every value, as in the OpenMDAO engine, so counts are comparable.
            let doe_row = match doe {
                Some((spec, seed)) => {
                    let mut dp = Sizing::build(&pv, base.w.clone())?;
                    dp.refs = base.refs.clone();
                    dp.loading_ref = base.loading_ref;
                    dp.ws_ref = base.ws_ref;
                    dp.n_g = base.n_g;
                    let d = doe::run(
                        &dp,
                        spec,
                        &[],
                        seed,
                        Some(doe::loading_range(base)),
                        &mut None,
                    )?;
                    Some(json!({
                        "samples": d["samples"],
                        "feasible": d["feasible"],
                        "best": d["best"].get("outputs").cloned().unwrap_or(Value::Null),
                    }))
                }
                None => None,
            };
            let mut row = json!({
                "value": v,
                "objective": base.w.iter().zip(vals.as_deref().unwrap_or(&[])).map(|((k, _), x)| (k.to_string(), json!(x))).collect::<serde_json::Map<_, _>>(),
                "w0": w0, "ws": o.x[0], "loading": o.x[1], "active": active,
                "feasible": feasible, "success": feasible && o.status == Status::Converged,
            });
            if let Some(d) = doe_row {
                row["doe"] = d;
            }
            rows.push(row);
        }
        out.push(json!({"param": st.path, "label": st.path, "dim": Value::Null, "rows": rows}));
    }
    let _ = t_start;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_accept_units() {
        let d = json!({"param": "constraints.0.altitude", "lower": "1000 ft", "upper": 2000.0});
        assert!((bound(&d, "lower", "constraints.0.altitude").unwrap() - 304.8).abs() < 1e-9);
        assert_eq!(
            bound(&d, "upper", "constraints.0.altitude").unwrap(),
            2000.0
        );
        let e = json!({"lower": "3 ft"});
        assert!(bound(&e, "lower", "aero.cd0").is_err());
        assert!(bound(&json!({}), "upper", "aero.cd0").is_err());
    }

    #[test]
    fn matches_rust_envelope_optimum() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "toml") {
                continue;
            }
            let Ok(p) = Project::from_toml(&std::fs::read_to_string(&path).unwrap()) else {
                continue;
            };
            let Some(d) = acd_core::solve_live(&p).design else {
                continue;
            };
            let opts = json!({});
            if unsupported(&p, &opts).is_some() {
                continue;
            }
            let r = run_native(&p, &opts, None).unwrap();
            let ours = r["design"]["w0"].as_f64().unwrap();
            let theirs = d.sized.w0;
            let (obj_ours, obj_theirs) = (r["objective"]["blend"].as_f64().unwrap(), 1.0);
            let _ = (obj_ours, obj_theirs);
            assert!(r["status"] != "infeasible", "{path:?}");
            assert!(
                ours <= theirs * (1.0 + 1e-3),
                "{path:?}: native {ours} vs rust {theirs}"
            );
            n += 1;
        }
        assert!(n >= 3, "only {n} examples compared");
    }
    fn carrier_example() -> (Project, Value) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/carrier_trainer_checks.toml");
        let text = std::fs::read_to_string(path).unwrap();
        (
            Project::from_toml(&text).unwrap(),
            crate::options_from_toml(&text).unwrap(),
        )
    }

    #[test]
    fn check_constraints_hold_the_design_on_the_sink_rate_ceiling() {
        let (p, opts) = carrier_example();
        assert!(unsupported(&p, &opts).is_none());
        let off = run_native(&p, &json!({}), None).unwrap();
        let on = run_native(&p, &opts, None).unwrap();
        assert_eq!(on["status"], "optimal");
        let rows: Vec<&Value> = on["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["kind"] == "check")
            .collect();
        assert_eq!(rows.len(), 3);
        let sink = rows
            .iter()
            .find(|c| c["name"] == "carrier: Approach sink rate")
            .unwrap();
        assert_eq!(sink["active"], true);
        let ws = on["design"]["ws"].as_f64().unwrap();
        assert!((ws / sink["ws_max"].as_f64().unwrap() - 1.0).abs() < 1e-8);
        // The ceiling is the exact inverse of the report check.
        let c = p.carrier.as_ref().unwrap();
        let aero = p.resolve().aero;
        let lim = acd_core::carrier::ws_limits(c, aero.cl_max_takeoff, aero.cl_max_landing);
        assert_eq!(lim.len(), 3);
        // Default behaviour is untouched: no check rows and a lighter wing loading limit.
        assert!(off["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["kind"] != "check"));
        assert!(ws < off["design"]["ws"].as_f64().unwrap());
        assert!(on["design"]["w0"].as_f64().unwrap() > off["design"]["w0"].as_f64().unwrap());
        let off_explicit =
            run_native(&p, &json!({"check_constraints": {"enabled": false}}), None).unwrap();
        assert_eq!(off_explicit["design"]["ws"], off["design"]["ws"]);
    }

    #[test]
    fn check_constraints_are_validated() {
        let (mut p, _) = carrier_example();
        let bad = |p: &Project, v: Value| with_checks(p, &json!({"check_constraints": v})).err();
        assert!(bad(&p, json!({"enabled": true, "sections": ["balance"]}))
            .unwrap()
            .contains("cannot be a constraint (constrainable: carrier, stability, solar)"));
        assert!(bad(&p, json!({"enabled": true, "sections": ["solar"]}))
            .unwrap()
            .contains("selects section 'solar' but the project has no [solar] table"));
        assert!(bad(
            &p,
            json!({"enabled": true, "checks": ["Static margin at this CG"]})
        )
        .unwrap()
        .contains("belongs to section 'stability', which is not in sections"));
        assert!(bad(&p, json!({"enabled": true, "checks": ["Gear stroke"]}))
            .unwrap()
            .contains("unknown check"));
        assert!(bad(&p, json!({"enabled": true, "bogus": 1}))
            .unwrap()
            .contains("unsupported"));
        p.carrier.as_mut().unwrap().catapult_end_speed = None;
        assert!(bad(
            &p,
            json!({"enabled": true, "checks": ["Wing loading over Eq. 5.10 limit"]})
        )
        .unwrap()
        .contains("no limit"));
        p.carrier = None;
        assert!(bad(&p, json!({"enabled": true}))
            .unwrap()
            .contains("no [carrier] table"));
    }

    fn example(name: &str) -> (Project, Value) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples")
            .join(name);
        let text = std::fs::read_to_string(path).unwrap();
        (
            Project::from_toml(&text).unwrap(),
            crate::options_from_toml(&text).unwrap(),
        )
    }

    fn row<'a>(r: &'a Value, name: &str) -> &'a Value {
        r["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap_or_else(|| panic!("no constraint row {name}"))
    }

    #[test]
    fn stability_checks_bind_the_aspect_ratio() {
        let (p, opts) = example("stability_checks_light.toml");
        assert!(unsupported(&p, &opts).is_none());
        let mut off_opts = opts.clone();
        off_opts["check_constraints"] = json!({"enabled": false});
        let off = run_native(&p, &off_opts, None).unwrap();
        let on = run_native(&p, &opts, None).unwrap();
        assert_eq!(on["status"], "optimal");
        let checks = on["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["kind"] == "check")
            .count();
        assert_eq!(checks, 6);
        let sm = row(&on, "stability: Static margin at this CG (upper bound)");
        assert_eq!(sm["active"], true);
        assert!(sm["multiplier"].as_f64().unwrap() > 0.0);
        assert!(sm.get("ws_max").is_none());
        // The aft-most CG static margin follows the aspect ratio: the optimizer moves it off the
        // unconstrained design's bound to meet the class band.
        let ar = |r: &Value| r["design"]["geometry"]["aspect_ratio"].as_f64().unwrap();
        assert!((ar(&on) - ar(&off)).abs() > 0.5);
        assert!(off["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["kind"] != "check"));
        // The margin is the report's: at the optimum the static margin of the most aft CG equals
        // the upper end of the class band.
        let (class_lo, class_hi) = p.stability.as_ref().unwrap().class.static_margin_limits();
        assert!(class_lo < class_hi);
        let mut st = p.stability.clone().unwrap();
        st.aspect_ratio = ar(&on);
        let area = on["design"]["wing_area"].as_f64().unwrap();
        let r = acd_core::stability::analyse(&st, area).unwrap();
        let sized = &on["design"];
        let ctx = acd_core::balance::BalanceContext {
            empty_kg: sized["empty"].as_f64().unwrap(),
            payload_kg: p.masses.payload.0,
            fuel_kg: sized["fuel"].as_f64().unwrap(),
            fuel_reserve_factor: p.masses.fuel_reserve_factor,
            cl_max_landing: p.resolve().aero.cl_max_landing,
            wing_area: area,
            stability: Some((&st, &r)),
        };
        let sm_aft = acd_core::balance::analyse(p.balance.as_ref().unwrap(), &ctx)
            .unwrap()
            .static_margin_aft
            .unwrap();
        assert!((sm_aft - class_hi).abs() < 1e-5, "{sm_aft} vs {class_hi}");
    }

    #[test]
    fn solar_cruise_cl_ceiling_binds() {
        let (p, opts) = example("solar_hale_checks.toml");
        let on = run_native(&p, &opts, None).unwrap();
        assert_eq!(on["status"], "optimal");
        let r = row(&on, "solar: Cruise CL over 0.9 CLmax");
        assert_eq!(r["active"], true);
        let ws = on["design"]["ws"].as_f64().unwrap();
        assert!((ws / r["ws_max"].as_f64().unwrap() - 1.0).abs() < 1e-8);
        // At that wing loading the report check sits on its limit.
        let aero = p.resolve().aero;
        let lim = acd_core::solar::ws_limits(p.solar.as_ref().unwrap(), aero.cl_max_clean);
        assert!((lim[0].1 - ws).abs() < 1e-6 * ws);
        // An overridden mass or wing area removes the limit (no W/S dependence left).
        let mut q = p.clone();
        q.solar.as_mut().unwrap().mass = Some(acd_core::units::Qty(200.0));
        assert!(acd_core::solar::ws_limits(q.solar.as_ref().unwrap(), 1.4).is_empty());
        assert!(
            with_checks(&q, &opts).err().is_none(),
            "default selection drops the unavailable check"
        );
        let e = with_checks(
            &q,
            &json!({"check_constraints": {"enabled": true, "sections": ["solar"],
                "checks": ["Cruise CL over 0.9 CLmax"]}}),
        )
        .err()
        .unwrap();
        assert!(e.contains("mass and wing_area_m2 must be unset"), "{e}");
    }
}
