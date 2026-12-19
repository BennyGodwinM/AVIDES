//! Unit handling. The engine works in SI internally; inputs may be written as
//! `"5000 ft"` style strings (a bare number means SI) and outputs can be
//! displayed in either unit system.

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dim {
    Length,
    Speed,
    Mass,
    Force,
    Time,
    Area,
    WingLoading,
    Sfc,
    /// Force shown in N (SI) or lbf, without the kN scaling of [`Dim::Force`] (weights, loads).
    Weight,
    /// kg/m3 or slug/ft3.
    Density,
    /// Pa or psf.
    Pressure,
    /// kN m or lbf ft.
    Moment,
    /// Rate of climb: m/s or ft/min.
    ClimbRate,
    /// Long distance (range): km or nmi.
    Range,
    /// Structural areal density: kg/m2 or lb/ft2.
    ArealDensity,
    /// Volume: m3 or ft3.
    Volume,
    /// Small area (cross-sections): cm2 or in2.
    SmallArea,
    /// Mass flow: kg/s or lb/s.
    MassFlow,
    /// Moment in N m (not kN m): N m or lbf ft.
    MomentNm,
    /// Specific fuel consumption of jets: mg/(N s) or lb/(lbf h).
    SfcMass,
    /// Altitude in thousands: km or kft (figure axes).
    AltKilo,
}

/// (unit name, dimension, factor to SI)
const G0: f64 = 9.80665;
const UNITS: &[(&str, Dim, f64)] = &[
    ("m", Dim::Length, 1.0),
    ("km", Dim::Length, 1000.0),
    ("ft", Dim::Length, 0.3048),
    ("in", Dim::Length, 0.0254),
    ("nmi", Dim::Length, 1852.0),
    ("nm", Dim::Length, 1852.0),
    ("mi", Dim::Length, 1609.344),
    ("m/s", Dim::Speed, 1.0),
    ("kt", Dim::Speed, 1852.0 / 3600.0),
    ("kts", Dim::Speed, 1852.0 / 3600.0),
    ("km/h", Dim::Speed, 1.0 / 3.6),
    ("kph", Dim::Speed, 1.0 / 3.6),
    ("mph", Dim::Speed, 0.44704),
    ("ft/s", Dim::Speed, 0.3048),
    ("fps", Dim::Speed, 0.3048),
    ("ft/min", Dim::Speed, 0.3048 / 60.0),
    ("fpm", Dim::Speed, 0.3048 / 60.0),
    ("kg", Dim::Mass, 1.0),
    ("g", Dim::Mass, 0.001),
    ("lb", Dim::Mass, 0.45359237),
    ("lbm", Dim::Mass, 0.45359237),
    ("N", Dim::Force, 1.0),
    ("kN", Dim::Force, 1000.0),
    ("lbf", Dim::Force, 4.4482216152605),
    ("s", Dim::Time, 1.0),
    ("min", Dim::Time, 60.0),
    ("h", Dim::Time, 3600.0),
    ("hr", Dim::Time, 3600.0),
    ("m2", Dim::Area, 1.0),
    ("ft2", Dim::Area, 0.09290304),
    ("N/m2", Dim::WingLoading, 1.0),
    ("Pa", Dim::WingLoading, 1.0),
    ("psf", Dim::WingLoading, 4.4482216152605 / 0.09290304),
    ("lbf/ft2", Dim::WingLoading, 4.4482216152605 / 0.09290304),
    ("kg/m2", Dim::WingLoading, G0),
    ("1/s", Dim::Sfc, 1.0),
    ("1/h", Dim::Sfc, 1.0 / 3600.0),
    ("1/hr", Dim::Sfc, 1.0 / 3600.0),
    ("lb/lbf/h", Dim::Sfc, 1.0 / 3600.0),
];

#[derive(Debug, Clone, thiserror::Error)]
pub enum UnitError {
    #[error("cannot parse quantity '{0}' (expected a number or '<number> <unit>')")]
    Parse(String),
    #[error("unknown unit '{0}'")]
    Unknown(String),
    #[error("unit '{unit}' is not a {expected:?}")]
    WrongDim { unit: String, expected: Dim },
}

/// Parse `"5000 ft"` (or a bare SI number) into SI for the given dimension.
pub fn parse_quantity(s: &str, dim: Dim) -> Result<f64, UnitError> {
    let s = s.trim();
    let mut it = s.splitn(2, char::is_whitespace);
    let num = it.next().unwrap_or("");
    let value: f64 = num.parse().map_err(|_| UnitError::Parse(s.to_string()))?;
    if !value.is_finite() {
        return Err(UnitError::Parse(s.to_string()));
    }
    match it.next().map(str::trim).filter(|u| !u.is_empty()) {
        None => Ok(value),
        Some(unit) => {
            let (_, d, f) = UNITS
                .iter()
                .find(|(n, _, _)| *n == unit)
                .ok_or_else(|| UnitError::Unknown(unit.to_string()))?;
            if *d != dim {
                return Err(UnitError::WrongDim {
                    unit: unit.to_string(),
                    expected: dim,
                });
            }
            Ok(value * f)
        }
    }
}

/// A quantity stored in SI. The const parameter is a [`Dim`] tag so the unit
/// is checked when a project file is read.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Qty<const D: u8>(pub f64);

pub const LENGTH: u8 = 0;
pub const SPEED: u8 = 1;
pub const MASS: u8 = 2;
pub const FORCE: u8 = 3;
pub const TIME: u8 = 4;
pub const AREA: u8 = 5;
pub const WING_LOADING: u8 = 6;
pub const SFC: u8 = 7;

pub type Length = Qty<LENGTH>;
pub type Speed = Qty<SPEED>;
pub type Mass = Qty<MASS>;
pub type Time = Qty<TIME>;
pub type WingLoading = Qty<WING_LOADING>;
pub type Sfc = Qty<SFC>;

fn dim_of(d: u8) -> Dim {
    match d {
        LENGTH => Dim::Length,
        SPEED => Dim::Speed,
        MASS => Dim::Mass,
        FORCE => Dim::Force,
        TIME => Dim::Time,
        AREA => Dim::Area,
        WING_LOADING => Dim::WingLoading,
        _ => Dim::Sfc,
    }
}

impl<const D: u8> Serialize for Qty<D> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f64(self.0)
    }
}

impl<'de, const D: u8> Deserialize<'de> for Qty<D> {
    fn deserialize<De: Deserializer<'de>>(d: De) -> Result<Self, De::Error> {
        struct V(Dim);
        impl<'de> Visitor<'de> for V {
            type Value = f64;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                write!(f, "a number (SI) or a string like '5000 ft'")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<f64, E> {
                if v.is_finite() {
                    Ok(v)
                } else {
                    Err(E::custom("quantities must be finite numbers"))
                }
            }
            fn visit_i64<E>(self, v: i64) -> Result<f64, E> {
                Ok(v as f64)
            }
            fn visit_u64<E>(self, v: u64) -> Result<f64, E> {
                Ok(v as f64)
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<f64, E> {
                parse_quantity(v, self.0).map_err(E::custom)
            }
        }
        d.deserialize_any(V(dim_of(D))).map(Qty)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UnitSystem {
    #[default]
    Si,
    Imperial,
}

impl UnitSystem {
    /// Convert an SI value to this system; returns `(value, unit label)`.
    pub fn show(self, dim: Dim, si: f64) -> (f64, &'static str) {
        match (self, dim) {
            (UnitSystem::Si, Dim::Length) => (si, "m"),
            (UnitSystem::Si, Dim::Speed) => (si, "m/s"),
            (UnitSystem::Si, Dim::Mass) => (si, "kg"),
            (UnitSystem::Si, Dim::Force) => (si / 1000.0, "kN"),
            (UnitSystem::Si, Dim::Time) => (si / 3600.0, "h"),
            (UnitSystem::Si, Dim::Area) => (si, "m²"),
            (UnitSystem::Si, Dim::WingLoading) => (si, "N/m²"),
            (UnitSystem::Si, Dim::Sfc) => (si * 3600.0, "1/h"),
            (UnitSystem::Si, Dim::Weight) => (si, "N"),
            (UnitSystem::Si, Dim::Density) => (si, "kg/m³"),
            (UnitSystem::Si, Dim::Pressure) => (si, "Pa"),
            (UnitSystem::Si, Dim::Moment) => (si / 1000.0, "kN m"),
            (UnitSystem::Si, Dim::ClimbRate) => (si, "m/s"),
            (UnitSystem::Si, Dim::Range) => (si / 1000.0, "km"),
            (UnitSystem::Si, Dim::AltKilo) => (si / 1000.0, "km"),
            (UnitSystem::Si, Dim::ArealDensity) => (si, "kg/m²"),
            (UnitSystem::Imperial, Dim::ArealDensity) => (si * 0.09290304 / 0.45359237, "lb/ft²"),
            (UnitSystem::Si, Dim::Volume) => (si, "m³"),
            (UnitSystem::Si, Dim::SmallArea) => (si * 1.0e4, "cm²"),
            (UnitSystem::Si, Dim::MassFlow) => (si, "kg/s"),
            (UnitSystem::Si, Dim::MomentNm) => (si, "N m"),
            (UnitSystem::Si, Dim::SfcMass) => (si, "mg/(N s)"),
            (UnitSystem::Imperial, Dim::Volume) => (si / 0.028316846592, "ft³"),
            (UnitSystem::Imperial, Dim::SmallArea) => (si / 0.00064516, "in²"),
            (UnitSystem::Imperial, Dim::MassFlow) => (si / 0.45359237, "lb/s"),
            (UnitSystem::Imperial, Dim::MomentNm) => (si / (4.4482216152605 * 0.3048), "lbf ft"),
            // 1 mg/(N s) = 1e-6 kg/(N s); 1 lb/(lbf h) = 0.45359237 / 4.4482216152605 / 3600 kg/(N s).
            (UnitSystem::Imperial, Dim::SfcMass) => (
                si * 1.0e-6 / (0.45359237 / 4.4482216152605 / 3600.0),
                "lb/(lbf h)",
            ),
            (UnitSystem::Imperial, Dim::Weight) => (si / 4.4482216152605, "lbf"),
            // 1 slug/ft3 = 515.378819 kg/m3.
            (UnitSystem::Imperial, Dim::Density) => (si / 515.378819, "slug/ft³"),
            (UnitSystem::Imperial, Dim::Pressure) => (si / (4.4482216152605 / 0.09290304), "psf"),
            (UnitSystem::Imperial, Dim::Moment) => (si / (4.4482216152605 * 0.3048), "lbf ft"),
            (UnitSystem::Imperial, Dim::ClimbRate) => (si / (0.3048 / 60.0), "ft/min"),
            (UnitSystem::Imperial, Dim::Range) => (si / 1852.0, "nmi"),
            (UnitSystem::Imperial, Dim::AltKilo) => (si / 304.8, "kft"),
            (UnitSystem::Imperial, Dim::Length) => (si / 0.3048, "ft"),
            (UnitSystem::Imperial, Dim::Speed) => (si / (1852.0 / 3600.0), "kt"),
            (UnitSystem::Imperial, Dim::Mass) => (si / 0.45359237, "lb"),
            (UnitSystem::Imperial, Dim::Force) => (si / 4.4482216152605, "lbf"),
            (UnitSystem::Imperial, Dim::Time) => (si / 3600.0, "h"),
            (UnitSystem::Imperial, Dim::Area) => (si / 0.09290304, "ft²"),
            (UnitSystem::Imperial, Dim::WingLoading) => (si * 0.09290304 / 4.4482216152605, "psf"),
            (UnitSystem::Imperial, Dim::Sfc) => (si * 3600.0, "1/h"),
        }
    }

    /// Unit label in plain ASCII (`m2`, `N/m2`, `kg/m3`), for report tables whose text is
    /// typeset by a later pass. Other dimensions use the label of [`UnitSystem::show`].
    pub fn ascii(self, dim: Dim) -> &'static str {
        match (self, dim) {
            (UnitSystem::Si, Dim::Area) => "m2",
            (UnitSystem::Si, Dim::WingLoading) => "N/m2",
            (UnitSystem::Si, Dim::Density) => "kg/m3",
            (UnitSystem::Si, Dim::ArealDensity) => "kg/m2",
            (UnitSystem::Si, Dim::Volume) => "m3",
            (UnitSystem::Si, Dim::SmallArea) => "cm2",
            (UnitSystem::Imperial, Dim::Area) => "ft2",
            (UnitSystem::Imperial, Dim::Density) => "slug/ft3",
            (UnitSystem::Imperial, Dim::ArealDensity) => "lb/ft2",
            (UnitSystem::Imperial, Dim::Volume) => "ft3",
            (UnitSystem::Imperial, Dim::SmallArea) => "in2",
            (u, d) => u.show(d, 1.0).1,
        }
    }

    pub fn fmt(self, dim: Dim, si: f64) -> String {
        let (v, u) = self.show(dim, si);
        format!("{v:.1} {u}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_units() {
        assert!((parse_quantity("5000 ft", Dim::Length).unwrap() - 1524.0).abs() < 1e-9);
        assert_eq!(parse_quantity("12", Dim::Mass).unwrap(), 12.0);
        assert!((parse_quantity("100 psf", Dim::WingLoading).unwrap() - 4788.0258).abs() < 1e-2);
        assert!(parse_quantity("5 kg", Dim::Length).is_err());
        assert!(parse_quantity("5 furlong", Dim::Length).is_err());
        for bad in ["inf kg", "NaN kg", "-inf kg", "1e999 kg"] {
            assert!(parse_quantity(bad, Dim::Mass).is_err(), "{bad}");
        }
    }
    #[test]
    fn display_roundtrip() {
        let (v, u) = UnitSystem::Imperial.show(Dim::Length, 1524.0);
        assert_eq!(u, "ft");
        assert!((v - 5000.0).abs() < 1e-9);
    }
}
