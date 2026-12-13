//! The `[uncertainty]` project table: typed, validated.
//!
//! ```toml
//! [uncertainty]
//! samples = 2000
//! seed = 42
//! sampling = "lhs"            # "lhs" (default) or "monte_carlo"
//! reliability = 0.95
//! design_point = { ws = "70 psf", loading = 0.9 }   # optional fixed design to test
//!
//! [[uncertainty.inputs]]
//! name = "aero.cd0"
//! dist = "normal"             # normal | lognormal | uniform | triangular
//! spread = "relative"         # relative (default) or absolute
//! sd = 0.05                   # 5 % of the nominal value
//!
//! [[uncertainty.correlations]]
//! a = "aero.cd0"
//! b = "aero.k1"
//! rho = 0.5
//! ```

use crate::dist::{Base, Dist, Family};
use acd_core::units::WingLoading;
use acd_core::Project;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, thiserror::Error)]
pub enum SpecError {
    #[error("[uncertainty]: {0}")]
    Invalid(String),
}

fn bad<T>(m: impl Into<String>) -> Result<T, SpecError> {
    Err(SpecError::Invalid(m.into()))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spread {
    /// Spread values are fractions of the nominal value (0.05 = 5 %).
    #[default]
    Relative,
    /// Spread values are in the parameter's own SI units.
    Absolute,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sampling {
    #[default]
    Lhs,
    MonteCarlo,
}

impl Sampling {
    pub fn label(self) -> &'static str {
        match self {
            Sampling::Lhs => "Latin hypercube",
            Sampling::MonteCarlo => "Monte Carlo",
        }
    }
}

/// One uncertain input.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct InputSpec {
    /// Project parameter path, for example `aero.cd0`, `masses.payload`, `mission.cruise.sfc`,
    /// `constraints.cruise.mach`, `weight_model.empty_fraction_factor`.
    pub name: String,
    pub dist: Family,
    #[serde(default)]
    pub spread: Spread,
    /// Normal and lognormal: standard deviation (lognormal keeps the nominal as its mean).
    pub sd: Option<f64>,
    /// Uniform: half width about the nominal value.
    pub half_width: Option<f64>,
    /// Uniform and triangular: lower offset from the nominal (negative for a value below it).
    pub low: Option<f64>,
    /// Uniform and triangular: upper offset from the nominal.
    pub high: Option<f64>,
    /// Triangular: mode offset from the nominal (default 0).
    pub mode: Option<f64>,
    /// Shift of the mean from the nominal (normal), in the same convention as the spread.
    pub bias: Option<f64>,
    /// Hard physical truncation bounds (SI, absolute), applied by inverse-CDF so no sample is rejected.
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl InputSpec {
    pub fn new(name: &str, dist: Family) -> InputSpec {
        InputSpec {
            name: name.to_string(),
            dist,
            spread: Spread::Relative,
            sd: None,
            half_width: None,
            low: None,
            high: None,
            mode: None,
            bias: None,
            min: None,
            max: None,
        }
    }

    /// Build the absolute distribution around `nominal`.
    pub fn distribution(&self, nominal: f64) -> Result<Dist, SpecError> {
        let sc = match self.spread {
            Spread::Relative => nominal.abs(),
            Spread::Absolute => 1.0,
        };
        let need = |v: Option<f64>, what: &str| -> Result<f64, SpecError> {
            match v {
                Some(x) if x.is_finite() => Ok(x),
                _ => bad(format!(
                    "input '{}': {} distribution needs `{what}`",
                    self.name,
                    self.dist.label()
                )),
            }
        };
        let centre = nominal + self.bias.unwrap_or(0.0) * sc;
        let base = match self.dist {
            Family::Normal => {
                let sd = need(self.sd, "sd")? * sc;
                if !(sd > 0.0) {
                    return bad(format!("input '{}': sd must be positive", self.name));
                }
                Base::Normal { mean: centre, sd }
            }
            Family::Lognormal => {
                let sd = need(self.sd, "sd")? * sc;
                if !(sd > 0.0) || !(centre > 0.0) {
                    return bad(format!(
                        "input '{}': lognormal needs a positive sd and a positive nominal value",
                        self.name
                    ));
                }
                let s2 = (1.0 + (sd / centre).powi(2)).ln();
                Base::Lognormal {
                    mu: centre.ln() - 0.5 * s2,
                    sigma: s2.sqrt(),
                }
            }
            Family::Uniform => {
                let (a, b) = match (self.half_width, self.low, self.high) {
                    (Some(h), None, None) => (centre - h * sc, centre + h * sc),
                    (None, Some(l), Some(h)) => (nominal + l * sc, nominal + h * sc),
                    _ => {
                        return bad(format!(
                            "input '{}': uniform needs `half_width`, or both `low` and `high`",
                            self.name
                        ))
                    }
                };
                if !(b > a) {
                    return bad(format!("input '{}': uniform range is empty", self.name));
                }
                Base::Uniform { a, b }
            }
            Family::Triangular => {
                let l = need(self.low, "low")?;
                let h = need(self.high, "high")?;
                let m = self.mode.unwrap_or(0.0);
                let (a, c, b) = (nominal + l * sc, nominal + m * sc, nominal + h * sc);
                if !(a < b && a <= c && c <= b) {
                    return bad(format!(
                        "input '{}': triangular needs low < high and low <= mode <= high",
                        self.name
                    ));
                }
                Base::Triangular { a, c, b }
            }
        };
        let d = Dist::new(base, self.min, self.max);
        if !d.is_valid() {
            return bad(format!(
                "input '{}': the min/max window holds no probability mass",
                self.name
            ));
        }
        Ok(d)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Correlation {
    pub a: String,
    pub b: String,
    /// Normal-score (Gaussian copula) correlation between the two inputs, in (-1, 1).
    pub rho: f64,
}

/// What the robust optimiser minimises over the mass distribution of a fixed design.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RobustObjective {
    /// Expected mass.
    #[default]
    Mean,
    /// `mean + k sigma`.
    MeanKSigma { k: f64 },
    /// A percentile of the mass (0.95 = the mass that is exceeded in 5 percent of cases).
    Percentile { p: f64 },
}

impl RobustObjective {
    pub fn label(&self) -> String {
        match self {
            RobustObjective::Mean => "expected mass".into(),
            RobustObjective::MeanKSigma { k } => format!("mean + {k} sigma of mass"),
            RobustObjective::Percentile { p } => format!("{:.0}th percentile of mass", p * 100.0),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DesignPointSpec {
    pub ws: WingLoading,
    /// T/W (jets) or P/W (propellers, W/N).
    pub loading: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct UncertaintySpec {
    #[serde(default = "d_samples")]
    pub samples: usize,
    #[serde(default = "d_seed")]
    pub seed: u64,
    #[serde(default)]
    pub sampling: Sampling,
    #[serde(default = "d_rel")]
    pub reliability: f64,
    /// Fixed design to test; default is the nominal minimum-mass point.
    pub design_point: Option<DesignPointSpec>,
    #[serde(default)]
    pub robust_objective: RobustObjective,
    #[serde(default)]
    pub inputs: Vec<InputSpec>,
    #[serde(default)]
    pub correlations: Vec<Correlation>,
}

fn d_samples() -> usize {
    2000
}
fn d_seed() -> u64 {
    42
}
fn d_rel() -> f64 {
    0.95
}

impl Default for UncertaintySpec {
    fn default() -> Self {
        UncertaintySpec {
            samples: d_samples(),
            seed: d_seed(),
            sampling: Sampling::Lhs,
            reliability: d_rel(),
            design_point: None,
            robust_objective: RobustObjective::Mean,
            inputs: Vec::new(),
            correlations: Vec::new(),
        }
    }
}

impl UncertaintySpec {
    /// Read the `[uncertainty]` table of a project; `Ok(None)` when absent.
    pub fn from_project(p: &Project) -> Result<Option<UncertaintySpec>, SpecError> {
        match &p.uncertainty {
            None => Ok(None),
            Some(v) => {
                let s: UncertaintySpec = v
                    .clone()
                    .try_into()
                    .map_err(|e: toml::de::Error| SpecError::Invalid(e.to_string()))?;
                s.validate()?;
                Ok(Some(s))
            }
        }
    }

    /// Store the spec back into the project's `[uncertainty]` table.
    pub fn write_to(&self, p: &mut Project) -> Result<(), SpecError> {
        let v = toml::Value::try_from(self).map_err(|e| SpecError::Invalid(e.to_string()))?;
        p.uncertainty = Some(v);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), SpecError> {
        if self.samples < 10 || self.samples > 1_000_000 {
            return bad("samples must be between 10 and 1,000,000");
        }
        if !(self.reliability > 0.0 && self.reliability < 1.0) {
            return bad("reliability must be in (0, 1)");
        }
        match self.robust_objective {
            RobustObjective::MeanKSigma { k } if !(k.is_finite() && k >= 0.0) => {
                return bad("robust_objective.k must be >= 0")
            }
            RobustObjective::Percentile { p } if !(p > 0.0 && p < 1.0) => {
                return bad("robust_objective.p must be in (0, 1)")
            }
            _ => {}
        }
        for (i, a) in self.inputs.iter().enumerate() {
            if self.inputs[..i].iter().any(|b| b.name == a.name) {
                return bad(format!("input '{}' is listed twice", a.name));
            }
        }
        for c in &self.correlations {
            if !(c.rho > -1.0 && c.rho < 1.0) {
                return bad(format!(
                    "correlation {} / {}: rho must be in (-1, 1)",
                    c.a, c.b
                ));
            }
            for n in [&c.a, &c.b] {
                if !self.inputs.iter().any(|i| &i.name == n) {
                    return bad(format!(
                        "correlation refers to '{n}', which is not an input"
                    ));
                }
            }
            if c.a == c.b {
                return bad("a correlation needs two different inputs");
            }
        }
        // Positive definiteness is checked when the matrix is factorised.
        crate::sampling::cholesky_for(self).map(|_| ())?;
        Ok(())
    }
}
