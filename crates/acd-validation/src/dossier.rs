//! The validation dossier: published reference values, the AVIDES output compared with each, and
//! the error statistics per class.
//!
//! Textbook and aircraft-data values live in `dossier/cases.toml`; the real-aircraft redesign
//! benchmarks come from [`crate::benchmark::CASES`], so each published number is written once.
//! [`run`] evaluates everything. A case is *unexpected* when it misses its tolerance without being
//! a documented miss, or is listed as a miss and now passes; `acd validate` fails on those.

use crate::{benchmark, FT, PSF};
use acd_core::atmosphere::isa;
use acd_core::constraints::{Aero, Limit};
use acd_core::methods::{self, Method};
use acd_core::propulsion::Propulsion;
use acd_core::weights::{RaymerClass, RoskamClass, WeightModel};
use serde::{Deserialize, Serialize};

const LB: f64 = 0.453_592_37;
const CASES_TOML: &str = include_str!("../dossier/cases.toml");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verification {
    /// Read from the named book, data file or web page.
    Verified,
    /// Not checked against the named document.
    Unverified,
}

/// One entry of `dossier/cases.toml`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub class: String,
    pub title: String,
    pub quantity: String,
    pub unit: String,
    pub published: f64,
    /// Relative tolerance (0.01 is 1 percent).
    pub tolerance: f64,
    pub tolerance_origin: String,
    pub source: String,
    /// Page, table or equation.
    pub locator: String,
    pub status: Verification,
    /// Name of the evaluator that produces the AVIDES value.
    pub output: String,
    pub inputs: toml::Table,
    #[serde(default)]
    pub known_miss: bool,
}

/// A test file under `tests/`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suite {
    pub file: String,
    pub title: String,
    /// Its published values also appear as dossier cases.
    pub in_dossier: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    case: Vec<Case>,
    suite: Vec<Suite>,
}

/// The result of one comparison.
#[derive(Clone, Debug, Serialize)]
pub struct CaseResult {
    pub id: String,
    pub class: String,
    pub title: String,
    pub quantity: String,
    pub unit: String,
    pub published: f64,
    pub computed: f64,
    pub error_percent: f64,
    pub tolerance_percent: f64,
    pub tolerance_origin: String,
    pub source: String,
    pub locator: String,
    pub status: Verification,
    pub pass: bool,
    pub known_miss: bool,
}

impl CaseResult {
    /// Misses without being documented, or is documented as a miss and passes.
    pub fn unexpected(&self) -> bool {
        self.pass == self.known_miss
    }
}

/// Error statistics of the verified cases of one class.
#[derive(Clone, Debug, Serialize)]
pub struct ClassStats {
    pub class: String,
    pub verified: usize,
    /// Cases left out of the statistics because their published value is unverified.
    pub unverified: usize,
    pub mean_abs_error_percent: Option<f64>,
    pub rmspe_percent: Option<f64>,
    pub worst_case: Option<String>,
    pub worst_error_percent: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Dossier {
    pub version: &'static str,
    pub cases: Vec<CaseResult>,
    pub classes: Vec<ClassStats>,
    pub suites: Vec<Suite>,
}

fn parse() -> Result<File, String> {
    toml::from_str(CASES_TOML).map_err(|e| format!("dossier/cases.toml: {e}"))
}

fn num(t: &toml::Table, key: &str) -> Result<f64, String> {
    t.get(key)
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        .ok_or_else(|| format!("input `{key}` is missing or not a number"))
}

fn part<T: serde::de::DeserializeOwned>(t: &toml::Table, key: &str) -> Result<T, String> {
    t.get(key)
        .ok_or_else(|| format!("input `{key}` is missing"))?
        .clone()
        .try_into()
        .map_err(|e| format!("input `{key}`: {e}"))
}

fn polar(t: &toml::Table) -> Result<Aero, String> {
    let a: toml::Table = part(t, "aero")?;
    Ok(crate::aero(
        num(&a, "cd0")?,
        num(&a, "k1")?,
        num(&a, "cl_max")?,
    ))
}

fn condition(t: &toml::Table) -> Result<acd_core::constraints::Constraint, String> {
    let c: toml::Table = part(t, "constraint")?;
    let text = toml::to_string(&c).map_err(|e| e.to_string())?;
    toml::from_str::<acd_core::constraints::Constraint>(&text).map_err(|e| e.to_string())
}

/// The AVIDES value of one case, in the case's unit.
pub fn evaluate(output: &str, i: &toml::Table) -> Result<f64, String> {
    match output {
        "empty_weight" => {
            let w0 = num(i, "mtow_lb")? * LB;
            let model = match part::<String>(i, "model")?.as_str() {
                "raymer" => WeightModel::Raymer {
                    class: part::<RaymerClass>(i, "class")?,
                    composite: false,
                    variable_sweep: false,
                    adjust: Default::default(),
                },
                "roskam" => WeightModel::Roskam {
                    class: part::<RoskamClass>(i, "class")?,
                    adjust: Default::default(),
                },
                other => return Err(format!("unknown weight model `{other}`")),
            };
            let f = model
                .empty_fraction(w0)
                .ok_or("no empty-weight fraction for this class")?;
            Ok(f * w0 / LB)
        }
        "isa_theta" => Ok(isa(num(i, "altitude_ft")? * FT).theta),
        "isa_delta" => Ok(isa(num(i, "altitude_ft")? * FT).delta),
        "thrust_lapse" => {
            let p: Propulsion = part(i, "propulsion")?;
            Ok(p.alpha(num(i, "altitude_ft")? * FT, num(i, "mach")?))
        }
        "constraint_loading" => {
            let p: Propulsion = part(i, "propulsion")?;
            let ws = num(i, "ws_psf")? * PSF;
            match methods::evaluate(Method::Mattingly, &condition(i)?, &polar(i)?, &p, ws) {
                Limit::Loading(t) => Ok(t),
                other => Err(format!("expected a loading, got {other:?}")),
            }
        }
        "wing_loading_limit" => {
            // The stall limit does not depend on the engine; any propulsion model will do.
            let p = Propulsion::HighBypass {
                throttle_ratio: 1.0,
                engine: None,
            };
            let c = condition(i)?;
            match methods::evaluate(Method::Mattingly, &c, &polar(i)?, &p, 1.0) {
                Limit::MaxWingLoading(w) => Ok(w / PSF),
                other => Err(format!("expected a wing loading limit, got {other:?}")),
            }
        }
        "propeller" => propeller(i),
        other => Err(format!("unknown output `{other}`")),
    }
}

/// CT, CP or efficiency of a UIUC validation propeller at one advance ratio and its test rpm.
fn propeller(i: &toml::Table) -> Result<f64, String> {
    use acd_prop::bemt::{solve, Condition};
    use acd_prop::blade::{Blade, Propeller, Station};
    use acd_prop::polar::{ParametricPolar, Polar};
    const G10: &str = include_str!("../../acd-prop/data/validation/apcsp_10x6_geom.csv");
    const G14: &str = include_str!("../../acd-prop/data/validation/apcsp_14x13_geom.csv");
    const IN: f64 = 0.0254;
    let (geom, d_in) = match part::<String>(i, "prop")?.as_str() {
        "apc_10x6" => (G10, 10.0),
        "apc_14x13" => (G14, 14.0),
        other => return Err(format!("unknown propeller `{other}`")),
    };
    let radius = d_in * IN / 2.0;
    let mut stations = Vec::new();
    for line in geom.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        let g: Vec<f64> = line
            .split(',')
            .map(|x| x.trim().parse().map_err(|e| format!("{line}: {e}")))
            .collect::<Result<_, String>>()?;
        stations.push(Station {
            r: g[0] * radius,
            chord: g[1] * radius,
            beta_deg: g[2],
            t_c: 0.10,
        });
    }
    let p = Propeller {
        blade: Blade {
            n_blades: 2,
            radius,
            hub_radius: 0.15 * radius,
            stations,
        },
        polar: Polar::Parametric(ParametricPolar::small_prop()),
        pitch_offset_deg: 0.0,
        rotational_augmentation: true,
    };
    let rpm = num(i, "rpm")?;
    let v = num(i, "j")? * rpm / 60.0 * d_in * IN;
    let s = solve(&p, &Condition::isa(0.0, 0.0, v, rpm)).map_err(|e| e.to_string())?;
    match part::<String>(i, "quantity")?.as_str() {
        "ct" => Ok(s.ct),
        "cp" => Ok(s.cp),
        "eta" => Ok(s.eta),
        other => Err(format!("unknown quantity `{other}`")),
    }
}

/// The result of one `cases.toml` entry.
pub fn check(c: &Case) -> Result<CaseResult, String> {
    let computed = evaluate(&c.output, &c.inputs).map_err(|e| format!("{}: {e}", c.id))?;
    let error = (computed - c.published) / c.published.abs();
    Ok(CaseResult {
        id: c.id.clone(),
        class: c.class.clone(),
        title: c.title.clone(),
        quantity: c.quantity.clone(),
        unit: c.unit.clone(),
        published: c.published,
        computed,
        error_percent: error * 100.0,
        tolerance_percent: c.tolerance * 100.0,
        tolerance_origin: c.tolerance_origin.clone(),
        source: c.source.clone(),
        locator: c.locator.clone(),
        status: c.status,
        pass: error.abs() <= c.tolerance,
        known_miss: c.known_miss,
    })
}

fn benchmark_class(id: &str) -> &'static str {
    match id {
        "c172" | "pc12" => "ga",
        "b737" | "b737_raymer" | "b777" | "b777_raymer" => "transport",
        "f16" => "fighter",
        "t46a" => "trainer",
        "mq9" => "uav",
        _ => "other",
    }
}

fn benchmark_results() -> Result<Vec<CaseResult>, String> {
    let mut out = Vec::new();
    for case in benchmark::CASES {
        let r = benchmark::run(case)?;
        // A figure whose source reads "same, ..." refers to the one above it; write that out so
        // each case stands on its own when filtered or exported.
        let mut previous = "";
        for row in r.rows {
            let source = match row.source.strip_prefix("same") {
                Some(rest) if !previous.is_empty() => format!("{previous}{rest}"),
                _ => {
                    previous = row.source;
                    row.source.to_string()
                }
            };
            let q = row.quantity.label().to_lowercase().replace(' ', "_");
            out.push(CaseResult {
                id: format!("benchmark_{}_{q}", case.id),
                class: benchmark_class(case.id).to_string(),
                title: format!("{}, redesigned {}", row.quantity.label(), case.name),
                quantity: row.quantity.label().to_string(),
                unit: row.quantity.unit().to_string(),
                published: row.published,
                computed: row.sized,
                error_percent: row.error * 100.0,
                tolerance_percent: row.tolerance * 100.0,
                tolerance_origin: "conceptual-design budget of the benchmark suite".to_string(),
                source,
                locator: format!("benchmarks/{}.toml", case.id),
                status: match row.status {
                    benchmark::Status::Book | benchmark::Status::Web => Verification::Verified,
                    benchmark::Status::Assumed | benchmark::Status::Unverified => {
                        Verification::Unverified
                    }
                },
                pass: row.pass,
                known_miss: case.known_misses.contains(&row.quantity),
            });
        }
    }
    Ok(out)
}

/// Per-class statistics, sorted by class name.
pub fn class_stats(cases: &[CaseResult]) -> Vec<ClassStats> {
    let mut names: Vec<&str> = cases.iter().map(|c| c.class.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .map(|class| {
            let all: Vec<&CaseResult> = cases.iter().filter(|c| c.class == class).collect();
            let v: Vec<&&CaseResult> = all
                .iter()
                .filter(|c| c.status == Verification::Verified)
                .collect();
            let n = v.len() as f64;
            let some = !v.is_empty();
            let worst = v
                .iter()
                .max_by(|a, b| a.error_percent.abs().total_cmp(&b.error_percent.abs()));
            ClassStats {
                class: class.to_string(),
                verified: v.len(),
                unverified: all.len() - v.len(),
                mean_abs_error_percent: some
                    .then(|| v.iter().map(|c| c.error_percent.abs()).sum::<f64>() / n),
                rmspe_percent: some
                    .then(|| (v.iter().map(|c| c.error_percent.powi(2)).sum::<f64>() / n).sqrt()),
                worst_case: worst.map(|c| c.id.clone()),
                worst_error_percent: worst.map(|c| c.error_percent),
            }
        })
        .collect()
}

/// Evaluate the whole dossier.
pub fn run() -> Result<Dossier, String> {
    let file = parse()?;
    let mut cases = file.case.iter().map(check).collect::<Result<Vec<_>, _>>()?;
    cases.extend(benchmark_results()?);
    Ok(Dossier {
        version: env!("CARGO_PKG_VERSION"),
        classes: class_stats(&cases),
        cases,
        suites: file.suite,
    })
}

/// The `cases.toml` entries, without the benchmarks.
pub fn textbook_cases() -> Result<Vec<Case>, String> {
    Ok(parse()?.case)
}

impl Dossier {
    pub fn unexpected(&self) -> Vec<&CaseResult> {
        self.cases.iter().filter(|c| c.unexpected()).collect()
    }

    /// Plain-text report for the terminal.
    pub fn text(&self) -> String {
        use std::fmt::Write as _;
        let mut s = String::new();
        let _ = writeln!(
            s,
            "{:<34} {:>11} {:>11} {:>8} {:>6}  result",
            "case", "published", "AVIDES", "error", "tol"
        );
        for c in &self.cases {
            let result = match (c.pass, c.known_miss) {
                (true, false) => "pass",
                (false, true) => "known miss",
                (false, false) => "FAIL",
                (true, true) => "PASSES, listed as miss",
            };
            let _ = writeln!(
                s,
                "{:<34} {:>11} {:>11} {:>+7.1}% {:>5.1}%  {result}",
                c.id,
                short(c.published),
                short(c.computed),
                c.error_percent,
                c.tolerance_percent,
            );
        }
        s += "\nBy class (verified published values only):\n";
        for k in &self.classes {
            match (
                k.mean_abs_error_percent,
                k.rmspe_percent,
                k.worst_error_percent,
            ) {
                (Some(m), Some(r), Some(w)) => {
                    let _ = writeln!(
                        s,
                        "  {:<12} {:>3} cases, mean |error| {m:.1}%, RMSPE {r:.1}%, worst {w:+.1}% ({}){}",
                        k.class,
                        k.verified,
                        k.worst_case.as_deref().unwrap_or(""),
                        unverified_note(k.unverified)
                    );
                }
                _ => {
                    let _ = writeln!(
                        s,
                        "  {:<12} not validated{}",
                        k.class,
                        unverified_note(k.unverified)
                    );
                }
            }
        }
        let ci_only = self.suites.iter().filter(|x| !x.in_dossier).count();
        let _ = writeln!(
            s,
            "\n{ci_only} further test files are checked by `cargo test` in CI and not re-evaluated here."
        );
        s
    }
}

fn unverified_note(n: usize) -> String {
    if n == 0 {
        String::new()
    } else {
        format!(", {n} unverified left out")
    }
}

fn short(x: f64) -> String {
    if x.abs() >= 100.0 {
        format!("{x:.0}")
    } else if x.abs() >= 10.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.4}")
    }
}
