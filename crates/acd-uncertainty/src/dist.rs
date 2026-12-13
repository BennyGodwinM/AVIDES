//! Univariate distributions with CDF and inverse CDF (used for sampling by inversion, truncation
//! and Gaussian-copula correlation).

use serde::{Deserialize, Serialize};

/// Standard normal CDF through [`erfc`].
pub fn norm_cdf(x: f64) -> f64 {
    0.5 * erfc(-x / std::f64::consts::SQRT_2)
}

/// Complementary error function. Below 2 the convergent series `erf x = 2/sqrt(pi) e^(-x^2)
/// sum 2^n x^(2n+1) / (2n+1)!!` (all terms positive, no cancellation), above it the continued
/// fraction `erfc x = e^(-x^2) / sqrt(pi) / (x + (1/2)/(x + 1/(x + (3/2)/(x + ...))))`.
/// Relative accuracy about 1e-14.
pub fn erfc(x: f64) -> f64 {
    let ax = x.abs();
    let r = if ax < 2.0 {
        let x2 = ax * ax;
        let (mut term, mut sum) = (ax, ax);
        for n in 1..200 {
            term *= 2.0 * x2 / (2 * n + 1) as f64;
            sum += term;
            if term < 1e-18 * sum {
                break;
            }
        }
        1.0 - 2.0 / std::f64::consts::PI.sqrt() * (-x2).exp() * sum
    } else {
        let mut t = ax;
        for k in (1..=120).rev() {
            t = ax + 0.5 * k as f64 / t;
        }
        (-ax * ax).exp() / std::f64::consts::PI.sqrt() / t
    };
    if x < 0.0 {
        2.0 - r
    } else {
        r
    }
}

/// Inverse of the standard normal CDF (Wichura's AS 241, relative accuracy about 1e-16).
pub fn norm_inv(p: f64) -> f64 {
    if p <= 0.0 {
        return f64::NEG_INFINITY;
    }
    if p >= 1.0 {
        return f64::INFINITY;
    }
    let q = p - 0.5;
    if q.abs() <= 0.425 {
        let r = 0.180625 - q * q;
        return q
            * (((((((2.509_080_928_730_122_7e3 * r + 3.343_057_558_358_813e4) * r
                + 6.726_577_092_700_871e4)
                * r
                + 4.592_195_393_154_987e4)
                * r
                + 1.373_169_376_550_946_2e4)
                * r
                + 1.971_590_950_306_551_3e3)
                * r
                + 1.331_416_678_917_843_8e2)
                * r
                + 3.387_132_872_796_366_5)
            / (((((((5.226_495_278_852_854e3 * r + 2.872_908_573_572_194_3e4) * r
                + 3.930_789_580_009_271e4)
                * r
                + 2.121_379_430_158_659_7e4)
                * r
                + 5.394_196_021_424_751e3)
                * r
                + 6.871_870_074_920_579e2)
                * r
                + 4.231_333_070_160_091e1)
                * r
                + 1.0);
    }
    let r = if q < 0.0 { p } else { 1.0 - p };
    let r = (-r.ln()).sqrt();
    let v = if r <= 5.0 {
        let r = r - 1.6;
        (((((((7.745_450_142_783_414e-4 * r + 2.272_384_498_926_918_4e-2) * r
            + 2.417_807_251_774_506e-1)
            * r
            + 1.270_458_252_452_368_4)
            * r
            + 3.647_848_324_763_204_5)
            * r
            + 5.769_497_221_460_691)
            * r
            + 4.630_337_846_156_546)
            * r
            + 1.423_437_110_749_683_5)
            / (((((((1.050_750_071_644_416_9e-9 * r + 5.475_938_084_995_345e-4) * r
                + 1.519_866_656_361_645_7e-2)
                * r
                + 1.481_039_764_274_800_8e-1)
                * r
                + 6.897_673_349_851e-1)
                * r
                + 1.676_384_830_183_803_8)
                * r
                + 2.053_191_626_637_759)
                * r
                + 1.0)
    } else {
        let r = r - 5.0;
        (((((((2.010_334_399_292_288_1e-7 * r + 2.711_555_568_743_487_6e-5) * r
            + 1.242_660_947_388_078_4e-3)
            * r
            + 2.653_218_952_657_612_4e-2)
            * r
            + 2.965_605_718_285_048_7e-1)
            * r
            + 1.784_826_539_917_291_3)
            * r
            + 5.463_784_911_164_114)
            * r
            + 6.657_904_643_501_103)
            / (((((((2.044_263_103_389_939_7e-15 * r + 1.421_511_758_316_064e-7) * r
                + 1.846_318_317_510_054_8e-5)
                * r
                + 7.868_691_311_456_133e-4)
                * r
                + 1.487_536_129_085_061_5e-2)
                * r
                + 1.369_298_809_227_358e-1)
                * r
                + 5.998_322_065_558_88e-1)
                * r
                + 1.0)
    };
    if q < 0.0 {
        -v
    } else {
        v
    }
}

/// Family of a marginal distribution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Normal,
    Lognormal,
    Uniform,
    Triangular,
}

impl Family {
    pub const ALL: [Family; 4] = [
        Family::Normal,
        Family::Lognormal,
        Family::Uniform,
        Family::Triangular,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Family::Normal => "normal",
            Family::Lognormal => "lognormal",
            Family::Uniform => "uniform",
            Family::Triangular => "triangular",
        }
    }
}

/// A concrete (absolute-valued) distribution, optionally truncated to `[lo, hi]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Base {
    Normal {
        mean: f64,
        sd: f64,
    },
    /// `mu` and `sigma` are the mean and standard deviation of `ln X`.
    Lognormal {
        mu: f64,
        sigma: f64,
    },
    Uniform {
        a: f64,
        b: f64,
    },
    Triangular {
        a: f64,
        c: f64,
        b: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dist {
    pub base: Base,
    pub lo: f64,
    pub hi: f64,
    /// CDF values at the truncation bounds.
    f_lo: f64,
    f_hi: f64,
}

impl Dist {
    pub fn new(base: Base, lo: Option<f64>, hi: Option<f64>) -> Dist {
        let mut d = Dist {
            base,
            lo: lo.unwrap_or(f64::NEG_INFINITY),
            hi: hi.unwrap_or(f64::INFINITY),
            f_lo: 0.0,
            f_hi: 1.0,
        };
        d.f_lo = if lo.is_some() { d.base_cdf(d.lo) } else { 0.0 };
        d.f_hi = if hi.is_some() { d.base_cdf(d.hi) } else { 1.0 };
        d
    }

    /// False when the truncation window carries no probability.
    pub fn is_valid(&self) -> bool {
        self.f_hi - self.f_lo > 1e-12
    }

    fn base_cdf(&self, x: f64) -> f64 {
        match self.base {
            Base::Normal { mean, sd } => norm_cdf((x - mean) / sd),
            Base::Lognormal { mu, sigma } => {
                if x <= 0.0 {
                    0.0
                } else {
                    norm_cdf((x.ln() - mu) / sigma)
                }
            }
            Base::Uniform { a, b } => ((x - a) / (b - a)).clamp(0.0, 1.0),
            Base::Triangular { a, c, b } => {
                if x <= a {
                    0.0
                } else if x >= b {
                    1.0
                } else if x <= c {
                    (x - a) * (x - a) / ((b - a) * (c - a).max(1e-300))
                } else {
                    1.0 - (b - x) * (b - x) / ((b - a) * (b - c).max(1e-300))
                }
            }
        }
    }

    fn base_inv(&self, p: f64) -> f64 {
        match self.base {
            Base::Normal { mean, sd } => mean + sd * norm_inv(p),
            Base::Lognormal { mu, sigma } => (mu + sigma * norm_inv(p)).exp(),
            Base::Uniform { a, b } => a + p * (b - a),
            Base::Triangular { a, c, b } => {
                let fc = (c - a) / (b - a);
                if p < fc {
                    a + (p * (b - a) * (c - a)).sqrt()
                } else {
                    b - ((1.0 - p) * (b - a) * (b - c)).sqrt()
                }
            }
        }
    }

    /// CDF of the (truncated) distribution.
    pub fn cdf(&self, x: f64) -> f64 {
        if x <= self.lo {
            return 0.0;
        }
        if x >= self.hi {
            return 1.0;
        }
        ((self.base_cdf(x) - self.f_lo) / (self.f_hi - self.f_lo)).clamp(0.0, 1.0)
    }

    /// Quantile function (inverse CDF) of the truncated distribution.
    pub fn inv(&self, u: f64) -> f64 {
        let p = self.f_lo + u.clamp(0.0, 1.0) * (self.f_hi - self.f_lo);
        self.base_inv(p.clamp(1e-300, 1.0 - 1e-16))
            .clamp(self.lo, self.hi)
    }

    /// Mean and standard deviation of the untruncated distribution.
    pub fn moments(&self) -> (f64, f64) {
        match self.base {
            Base::Normal { mean, sd } => (mean, sd),
            Base::Lognormal { mu, sigma } => {
                let m = (mu + 0.5 * sigma * sigma).exp();
                (m, m * ((sigma * sigma).exp_m1()).sqrt())
            }
            Base::Uniform { a, b } => (0.5 * (a + b), (b - a) / 12f64.sqrt()),
            Base::Triangular { a, c, b } => {
                let m = (a + b + c) / 3.0;
                let v = (a * a + b * b + c * c - a * b - a * c - b * c) / 18.0;
                (m, v.max(0.0).sqrt())
            }
        }
    }
}
