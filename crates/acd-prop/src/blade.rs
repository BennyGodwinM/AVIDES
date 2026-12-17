//! Blade geometry.
use crate::polar::Polar;
use crate::{PropError, Result};
use serde::{Deserialize, Serialize};

/// One radial station. `beta_deg` is the geometric pitch angle between the section chord line and
/// the plane of rotation (twist plus collective), before any pitch offset.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Station {
    pub r: f64,
    pub chord: f64,
    pub beta_deg: f64,
    /// Thickness-to-chord ratio.
    #[serde(default = "tc_default")]
    pub t_c: f64,
}

fn tc_default() -> f64 {
    0.10
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Blade {
    pub n_blades: usize,
    pub radius: f64,
    pub hub_radius: f64,
    pub stations: Vec<Station>,
}

/// A propeller: blade, section polar and a collective pitch offset (fixed-pitch setting or the
/// variable-pitch trim) added to every station.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Propeller {
    pub blade: Blade,
    #[serde(default)]
    pub polar: Polar,
    #[serde(default)]
    pub pitch_offset_deg: f64,
    /// Du-Selig rotational augmentation of the section lift and drag (default on). Switched off
    /// only to compare against a blade-element code without a rotation correction (CCBlade).
    #[serde(default = "default_true")]
    pub rotational_augmentation: bool,
}

fn default_true() -> bool {
    true
}

impl Blade {
    pub fn validate(&self) -> Result<()> {
        if self.n_blades == 0 || self.radius <= 0.0 {
            return Err(PropError::Invalid(
                "blade needs blades >= 1 and radius > 0".into(),
            ));
        }
        if !(0.0..self.radius).contains(&self.hub_radius) {
            return Err(PropError::Invalid(
                "hub radius must be in [0, radius)".into(),
            ));
        }
        if self.stations.len() < 2 {
            return Err(PropError::Invalid("blade needs at least 2 stations".into()));
        }
        for w in self.stations.windows(2) {
            if w[1].r <= w[0].r {
                return Err(PropError::Invalid(
                    "blade stations must increase in radius".into(),
                ));
            }
        }
        if self
            .stations
            .iter()
            .any(|s| s.chord < 0.0 || s.r <= 0.0 || s.r > self.radius * 1.0001)
        {
            return Err(PropError::Invalid(
                "station radius must be in (0, R] and chord >= 0".into(),
            ));
        }
        Ok(())
    }

    pub fn diameter(&self) -> f64 {
        2.0 * self.radius
    }

    pub fn disc_area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }

    /// Linear interpolation of (chord, beta_deg, t_c) at radius `r` (clamped to the end stations).
    pub fn at(&self, r: f64) -> (f64, f64, f64) {
        let s = &self.stations;
        if r <= s[0].r {
            return (s[0].chord, s[0].beta_deg, s[0].t_c);
        }
        let n = s.len();
        if r >= s[n - 1].r {
            return (s[n - 1].chord, s[n - 1].beta_deg, s[n - 1].t_c);
        }
        let i = s.partition_point(|x| x.r <= r).clamp(1, n - 1);
        let t = (r - s[i - 1].r) / (s[i].r - s[i - 1].r);
        let l = |a: f64, b: f64| a + t * (b - a);
        (
            l(s[i - 1].chord, s[i].chord),
            l(s[i - 1].beta_deg, s[i].beta_deg),
            l(s[i - 1].t_c, s[i].t_c),
        )
    }

    /// Pitch angle at 0.75 R (the usual quoted blade angle), degrees.
    pub fn beta_75_deg(&self) -> f64 {
        self.at(0.75 * self.radius).1
    }

    /// Solidity `B * integral(c dr) / (pi R^2)`.
    pub fn solidity(&self) -> f64 {
        let mut a = 0.0;
        for w in self.stations.windows(2) {
            a += 0.5 * (w[0].chord + w[1].chord) * (w[1].r - w[0].r);
        }
        self.n_blades as f64 * a / self.disc_area()
    }

    /// Activity factor `AF = (1e5/16) * integral(c/D (r/R)^3 d(r/R))` per blade (Hamilton Standard).
    pub fn activity_factor(&self) -> f64 {
        let d = self.diameter();
        let mut a = 0.0;
        for w in self.stations.windows(2) {
            let f = |s: &Station| s.chord / d * (s.r / self.radius).powi(3);
            a += 0.5 * (f(&w[0]) + f(&w[1])) * (w[1].r - w[0].r) / self.radius;
        }
        1.0e5 / 16.0 * a
    }
}

impl Propeller {
    pub fn validate(&self) -> Result<()> {
        self.blade.validate()?;
        self.polar.validate()
    }

    /// Fixed-pitch setting expressed as the 0.75 R blade angle including the offset.
    pub fn beta_75_deg(&self) -> f64 {
        self.blade.beta_75_deg() + self.pitch_offset_deg
    }

    pub fn with_pitch(&self, offset_deg: f64) -> Propeller {
        let mut p = self.clone();
        p.pitch_offset_deg = offset_deg;
        p
    }
}
