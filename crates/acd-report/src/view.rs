//! Presentation data shared by the PDF, Excel and HTML writers.

use acd_core::pareto::Metric;
use acd_core::solve::{DesignPoint, Solution};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;

/// Everything a report needs.
#[derive(Clone, Copy)]
pub struct ReportInput<'a> {
    pub project: &'a Project,
    pub solution: &'a Solution,
    pub units: UnitSystem,
    pub pareto: Option<&'a acd_core::pareto::ParetoResult>,
    /// Design-space summary of the trade-study candidates, when computed.
    pub design_space: Option<&'a acd_core::design_space::DesignSpace>,
    /// Sensitivity tornado and growth factors (`acd-trades`), when computed.
    pub tornado: Option<&'a acd_trades::Tornado>,
    pub growth: Option<&'a acd_trades::Growth>,
    /// Uncertainty study (`acd-uncertainty`), when run.
    pub uncertainty: Option<&'a acd_uncertainty::StudyResult>,
}

impl<'a> ReportInput<'a> {
    pub fn new(project: &'a Project, solution: &'a Solution, units: UnitSystem) -> Self {
        ReportInput {
            project,
            solution,
            units,
            pareto: None,
            design_space: None,
            tornado: None,
            growth: None,
            uncertainty: None,
        }
    }
    pub fn with_uncertainty(mut self, u: &'a acd_uncertainty::StudyResult) -> Self {
        self.uncertainty = Some(u);
        self
    }
    pub fn with_trades(
        mut self,
        t: &'a acd_trades::Tornado,
        g: Option<&'a acd_trades::Growth>,
    ) -> Self {
        self.tornado = Some(t);
        self.growth = g;
        self
    }
    /// Display value and unit of a trade-study metric.
    pub fn out(&self, o: acd_trades::Out, si: f64) -> (f64, &'static str) {
        o.display(self.units, self.propeller(), si)
    }
    /// Text of an input value in the display units.
    pub fn param_text(&self, dim: Option<Dim>, si: f64) -> String {
        match dim {
            Some(Dim::Time) if si.abs() < 3600.0 => format!("{} s", sig3(si)),
            Some(d) => {
                let (v, u) = self.units.show(d, si);
                format!("{} {u}", sig3(v))
            }
            None => sig3(si),
        }
    }
    pub fn with_pareto(mut self, p: &'a acd_core::pareto::ParetoResult) -> Self {
        self.pareto = Some(p);
        self
    }
    pub fn with_design_space(mut self, d: &'a acd_core::design_space::DesignSpace) -> Self {
        self.design_space = Some(d);
        self
    }
    pub fn propeller(&self) -> bool {
        self.project.propulsion.is_propeller()
    }
    pub fn mass(&self, si: f64) -> (f64, &'static str) {
        self.units.show(Dim::Mass, si)
    }
    pub fn ws(&self, si: f64) -> (f64, &'static str) {
        self.units.show(Dim::WingLoading, si)
    }
    pub fn area(&self, si: f64) -> (f64, &'static str) {
        self.units.show(Dim::Area, si)
    }
    pub fn installed(&self, si: f64) -> (f64, &'static str) {
        Metric::InstalledPower.display(self.units, self.propeller(), si)
    }
    pub fn installed_name(&self) -> &'static str {
        if self.propeller() {
            "Sea-level static power"
        } else {
            "Sea-level static thrust"
        }
    }
    pub fn units_name(&self) -> &'static str {
        match self.units {
            UnitSystem::Si => "SI",
            UnitSystem::Imperial => "Imperial",
        }
    }
}

/// Thousands-grouped fixed-point number.
pub fn num(v: f64, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, v.abs());
    let (int, frac) = match s.split_once('.') {
        Some((a, b)) => (a.to_string(), Some(b.to_string())),
        None => (s, None),
    };
    let mut g = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            g.push(',');
        }
        g.push(c);
    }
    let sign = if v < 0.0 && s_nonzero(&g, &frac) {
        "-"
    } else {
        ""
    };
    match frac {
        Some(f) => format!("{sign}{g}.{f}"),
        None => format!("{sign}{g}"),
    }
}
fn s_nonzero(g: &str, f: &Option<String>) -> bool {
    g.chars().any(|c| c.is_ascii_digit() && c != '0')
        || f.as_ref().is_some_and(|f| f.chars().any(|c| c != '0'))
}

/// Value with unit, e.g. "12,345 kg".
pub fn with_unit(v: (f64, &str), decimals: usize) -> String {
    format!("{} {}", num(v.0, decimals), v.1)
}

pub const WEIGHT_NAMES: [&str; 5] = [
    "Payload + crew",
    "Fuel (incl. reserve)",
    "Wing",
    "Engines",
    "Fuselage, systems, other",
];
pub const WEIGHT_SHORT: [&str; 5] = ["Payload", "Fuel", "Wing", "Engines", "Other empty"];

pub fn weight_items(d: &DesignPoint) -> [f64; 5] {
    [
        d.sized.payload,
        d.sized.fuel,
        d.sized.wing,
        d.sized.engine,
        // The PDF and Excel tables have no separate growth row: the margin is shown inside
        // "other empty" so the items still sum to the takeoff weight (the note names it).
        d.sized.fixed + d.sized.growth,
    ]
}

pub struct MarginRow {
    pub name: String,
    pub required: Option<f64>,
    /// (design loading - required) / design loading.
    pub margin: Option<f64>,
    pub active: bool,
}

pub fn margin_rows(d: &DesignPoint) -> Vec<MarginRow> {
    d.per_constraint
        .iter()
        .map(|(n, v)| MarginRow {
            name: n.clone(),
            required: *v,
            margin: v.map(|v| (d.loading - v) / d.loading),
            active: d.active.contains(n),
        })
        .collect()
}

/// (label, value in display units, unit, decimals) rows describing the design point.
pub fn design_rows(r: &ReportInput, d: &DesignPoint) -> Vec<(String, f64, String, usize)> {
    let s = r.solution;
    let m = |si: f64| r.mass(si);
    let mut v = vec![
        ("Takeoff weight".to_string(), m(d.sized.w0), 0),
        ("Empty weight".to_string(), m(d.sized.empty), 0),
        ("Fuel weight".to_string(), m(d.sized.fuel), 0),
        ("Payload + crew".to_string(), m(d.sized.payload), 0),
        ("Wing area".to_string(), r.area(d.wing_area), 1),
        ("Wing loading W/S".to_string(), r.ws(d.ws), 1),
        (
            format!("{} (sea-level static)", s.axis_label),
            (d.loading, ""),
            3,
        ),
        (r.installed_name().to_string(), r.installed(d.installed), 1),
    ];
    v.push((
        format!("Objective: minimum {}", s.objective_label),
        m(d.objective),
        0,
    ));
    v.into_iter()
        .map(|(l, (x, u), dec)| (l, x, u.to_string(), dec))
        .collect()
}

fn walk(v: &serde_json::Value, path: &str, out: &mut Vec<(String, String)>) {
    use serde_json::Value::*;
    match v {
        Object(m) => {
            for (k, x) in m {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                walk(x, &p, out);
            }
        }
        Array(a) => {
            for (i, x) in a.iter().enumerate() {
                let tag = x
                    .get("name")
                    .and_then(|n| n.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| i.to_string());
                walk(x, &format!("{path}[{tag}]"), out);
            }
        }
        Null => {}
        String(s) => out.push((path.to_string(), s.clone())),
        Number(n) => out.push((
            path.to_string(),
            n.as_f64().map_or(n.to_string(), trim_float),
        )),
        Bool(b) => out.push((path.to_string(), b.to_string())),
    }
}

fn trim_float(f: f64) -> String {
    let s = format!("{f:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() {
        "0".into()
    } else {
        s.to_string()
    }
}

/// Flattened `(path, value)` list of the project inputs in SI (as the engine stores them).
pub fn flatten_inputs(p: &Project) -> Vec<(String, String)> {
    let v = serde_json::to_value(p).unwrap_or(serde_json::Value::Null);
    let mut out = Vec::new();
    walk(&v, "", &mut out);
    out
}

/// Evenly spaced subset of `0..n` with at most `max` entries (always includes both ends).
pub fn sample_indices(n: usize, max: usize) -> Vec<usize> {
    if n <= max || max < 2 {
        return (0..n).collect();
    }
    (0..max).map(|i| i * (n - 1) / (max - 1)).collect()
}

/// "Nice" axis ticks covering `[lo, hi]` with about `count` intervals.
pub fn nice_ticks(lo: f64, hi: f64, count: usize) -> Vec<f64> {
    let span = (hi - lo).max(1e-12);
    let raw = span / count.max(1) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * mag);
    let mut t = (lo / step).ceil() * step;
    let mut out = Vec::new();
    while t <= hi + step * 1e-9 {
        out.push(if t.abs() < step * 1e-9 { 0.0 } else { t });
        t += step;
    }
    out
}

/// Three-ish significant figures for table cells.
pub fn sig3(v: f64) -> String {
    let a = v.abs();
    if !v.is_finite() {
        "-".into()
    } else if a >= 1000.0 {
        num(v, 0)
    } else if a >= 10.0 {
        format!("{v:.1}")
    } else if a >= 1.0 {
        format!("{v:.2}")
    } else if a == 0.0 {
        "0".into()
    } else {
        format!("{v:.4}")
    }
}

/// Rows of the growth-factor table: driver, change of takeoff mass, step, elasticity.
pub fn growth_rows(r: &ReportInput, g: &acd_trades::Growth) -> Vec<[String; 4]> {
    use acd_trades::Driver;
    g.ranking
        .iter()
        .map(|&i| {
            let f = &g.factors[i];
            let ratio = matches!(f.driver, Driver::Payload | Driver::EmptyWeight);
            let change = if ratio {
                format!("{:.2} per 1", f.d_w0)
            } else {
                let (v, u) = r.mass(f.d_w0);
                format!("{v:+.1} {u}")
            };
            [
                f.label.to_string(),
                change,
                f.per_label.to_string(),
                format!("{:+.3}", f.elasticity),
            ]
        })
        .collect()
}

/// Entries of the tornado to print: largest takeoff-mass swing first, at most `n`.
pub fn tornado_top(t: &acd_trades::Tornado, n: usize) -> Vec<&acd_trades::TornadoEntry> {
    let mut v: Vec<&acd_trades::TornadoEntry> = t.entries.iter().collect();
    v.sort_by(|a, b| {
        b.effect(acd_trades::Out::W0)
            .swing()
            .total_cmp(&a.effect(acd_trades::Out::W0).swing())
    });
    v.truncate(n);
    v
}
