//! Payload and weapons-bay sizing: a list of stores (missiles, bombs, tanks) with the internal
//! bay volume, length and width they need, the external drag increment of the ones carried on
//! pylons, and the total store mass.
//!
//! This is report-only post-processing. It does not feed the constraint diagram, the sizing
//! loop or the Python optimizer: `masses.payload` stays the sizing input, and the drag increment
//! is printed so you can add it to `aero.cd0` (or a constraint's flap-drag increment) yourself.
//!
//! Sources
//! * Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., Sec. 9.5 (weapons carriage:
//!   internal, semi-submerged, conformal and external carriage; only internal carriage removes
//!   the weapons from the radar cross section) and Table 15.3 (AIM-9 about 200 lb).
//! * Raymer Ch. 12, "Miscellaneous Drags" (Figs. 12.24 to 12.26): external stores are handled
//!   as a drag area D/q, and CD0 increment = (D/q) / S_ref.
//! * Nicolai and Carichner, *Fundamentals of Aircraft and Airship Design*, Vol. 1, Fig. 13.24:
//!   incremental CD0 for external stores, referenced to a 280 ft2 wing.
//! * Store dimensions: public US Air Force and US Navy fact sheets (rounded; check the exact
//!   variant before relying on them).

use crate::units::{Length, Mass, Qty};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Carriage {
    Internal,
    #[default]
    External,
}

/// One kind of store carried by the aircraft (`[[stores]]`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Store {
    pub name: String,
    #[serde(default = "one")]
    pub count: u32,
    /// Mass of one store.
    pub mass: Mass,
    /// Overall length of one store.
    pub length: Length,
    /// Body diameter of one store.
    pub diameter: Length,
    #[serde(default)]
    pub carriage: Carriage,
}

fn one() -> u32 {
    1
}

/// `[store_options]`: layout and drag assumptions (all optional).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StoreOptions {
    /// Internal stores side by side across the bay (columns); the rest stack along its length.
    #[serde(default = "d_abreast")]
    pub abreast: u32,
    /// Clearance added around each internal store (fraction of its size), for launch and handling.
    #[serde(default = "d_clear")]
    pub clearance: f64,
    /// Drag coefficient of one external store on its frontal area (subsonic, an assumption that
    /// reproduces the order of Raymer Figs. 12.24 to 12.26 and Nicolai Fig. 13.24).
    #[serde(default = "d_cdf")]
    pub cd_frontal: f64,
    /// Extra drag area of one pylon or rail station, m2 (assumption).
    #[serde(default = "d_pylon")]
    pub pylon_drag_area: f64,
    /// Interference factor on the external store drag.
    #[serde(default = "d_int")]
    pub interference: f64,
}
fn d_abreast() -> u32 {
    1
}
fn d_clear() -> f64 {
    0.10
}
fn d_cdf() -> f64 {
    0.30
}
fn d_pylon() -> f64 {
    0.01
}
fn d_int() -> f64 {
    1.15
}
impl Default for StoreOptions {
    fn default() -> Self {
        StoreOptions {
            abreast: d_abreast(),
            clearance: d_clear(),
            cd_frontal: d_cdf(),
            pylon_drag_area: d_pylon(),
            interference: d_int(),
        }
    }
}

impl StoreOptions {
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=8).contains(&self.abreast) {
            return Err("store_options.abreast must be 1 to 8".into());
        }
        if !(self.clearance >= 0.0 && self.clearance <= 1.0) {
            return Err("store_options.clearance must be in [0, 1]".into());
        }
        if !(self.cd_frontal > 0.0 && self.cd_frontal < 2.0) {
            return Err("store_options.cd_frontal must be in (0, 2)".into());
        }
        if !(self.pylon_drag_area >= 0.0) {
            return Err("store_options.pylon_drag_area must not be negative".into());
        }
        if !(self.interference >= 1.0 && self.interference <= 3.0) {
            return Err("store_options.interference must be in [1, 3]".into());
        }
        Ok(())
    }
}

/// Validate the list of stores.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn validate(stores: &[Store], opt: &StoreOptions) -> Result<(), String> {
    opt.validate()?;
    for s in stores {
        let n = &s.name;
        if s.name.trim().is_empty() {
            return Err("a store needs a name".into());
        }
        if s.count == 0 || s.count > 500 {
            return Err(format!("store '{n}': count must be 1 to 500"));
        }
        if !(s.mass.0 > 0.0) || !(s.length.0 > 0.0) || !(s.diameter.0 > 0.0) {
            return Err(format!(
                "store '{n}': mass, length and diameter must be positive"
            ));
        }
        if s.diameter.0 > s.length.0 * 2.0 || s.length.0 > 30.0 || s.mass.0 > 50_000.0 {
            return Err(format!(
                "store '{n}': dimensions are not plausible for a store"
            ));
        }
    }
    Ok(())
}

/// A row of the built-in table of public store dimensions.
#[derive(Clone, Copy, Debug)]
pub struct KnownStore {
    pub name: &'static str,
    pub mass_kg: f64,
    pub length_m: f64,
    pub diameter_m: f64,
    pub source: &'static str,
}

/// Public store dimensions (rounded). Masses are the usual quoted weights.
pub const KNOWN_STORES: &[KnownStore] = &[
    KnownStore {
        name: "AIM-9X",
        mass_kg: 85.3,
        length_m: 3.02,
        diameter_m: 0.127,
        source: "US Navy / USAF AIM-9 fact sheet (AIM-9M: 2.87 m, 85.5 kg); Raymer Table 15.3 gives 200 lb for the older Sidewinder",
    },
    KnownStore {
        name: "AIM-120C",
        mass_kg: 152.0,
        length_m: 3.66,
        diameter_m: 0.178,
        source: "USAF AIM-120 AMRAAM fact sheet (about 335 lb, 12 ft long, 7 in diameter)",
    },
    KnownStore {
        name: "Mk-82",
        mass_kg: 227.0,
        length_m: 2.21,
        diameter_m: 0.273,
        source: "US Navy / USAF Mk 80 series fact sheet (500 lb class, 87 in, 10.75 in)",
    },
    KnownStore {
        name: "GBU-12",
        mass_kg: 277.0,
        length_m: 3.33,
        diameter_m: 0.273,
        source: "USAF GBU-12 Paveway II fact sheet (about 610 lb, 131 in)",
    },
    KnownStore {
        name: "GBU-38 JDAM",
        mass_kg: 241.0,
        length_m: 2.35,
        diameter_m: 0.273,
        source: "USAF JDAM fact sheet (Mk 82 body, about 531 lb)",
    },
    KnownStore {
        name: "GBU-31 JDAM",
        mass_kg: 925.0,
        length_m: 3.87,
        diameter_m: 0.46,
        source: "USAF JDAM fact sheet (Mk 84 body, about 2,036 lb)",
    },
];

/// Look up a table entry by name, ignoring case, spaces and hyphens.
pub fn known(name: &str) -> Option<&'static KnownStore> {
    let key = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };
    let k = key(name);
    KNOWN_STORES.iter().find(|s| key(s.name) == k)
}

impl KnownStore {
    /// A store of this type (external by default).
    pub fn to_store(&self, count: u32, carriage: Carriage) -> Store {
        Store {
            name: self.name.to_string(),
            count,
            mass: Qty(self.mass_kg),
            length: Qty(self.length_m),
            diameter: Qty(self.diameter_m),
            carriage,
        }
    }
}

/// Result of [`size`].
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct StoresReport {
    pub total_mass: f64,
    pub internal_mass: f64,
    pub external_mass: f64,
    pub internal_count: u32,
    pub external_count: u32,
    /// Weapons-bay length, width, height and volume (m, m3); zero when nothing is internal.
    pub bay_length: f64,
    pub bay_width: f64,
    pub bay_height: f64,
    pub bay_volume: f64,
    /// Drag area of the external stores, m2 (D/q).
    pub external_drag_area: f64,
}

impl StoresReport {
    /// CD0 increment of the external stores for a reference area (m2).
    pub fn delta_cd0(&self, s_ref: f64) -> f64 {
        if s_ref > 0.0 {
            self.external_drag_area / s_ref
        } else {
            0.0
        }
    }
}

/// Size the bay and the external drag. Internal stores are dealt round-robin into
/// `abreast` columns (longest first); the bay is as long as the longest column (stores end to
/// end with clearance), as wide as the columns side by side, and as tall as the largest store.
pub fn size(stores: &[Store], opt: &StoreOptions) -> StoresReport {
    let mut r = StoresReport {
        total_mass: 0.0,
        internal_mass: 0.0,
        external_mass: 0.0,
        internal_count: 0,
        external_count: 0,
        bay_length: 0.0,
        bay_width: 0.0,
        bay_height: 0.0,
        bay_volume: 0.0,
        external_drag_area: 0.0,
    };
    // (length, diameter) of every internal store, one entry per item
    let mut internal: Vec<(f64, f64)> = Vec::new();
    for s in stores {
        let m = s.mass.0 * s.count as f64;
        r.total_mass += m;
        match s.carriage {
            Carriage::Internal => {
                r.internal_mass += m;
                r.internal_count += s.count;
                for _ in 0..s.count {
                    internal.push((s.length.0, s.diameter.0));
                }
            }
            Carriage::External => {
                r.external_mass += m;
                r.external_count += s.count;
                let a = std::f64::consts::FRAC_PI_4 * s.diameter.0 * s.diameter.0;
                r.external_drag_area +=
                    s.count as f64 * (opt.cd_frontal * a * opt.interference + opt.pylon_drag_area);
            }
        }
    }
    if !internal.is_empty() {
        internal.sort_by(|a, b| b.0.total_cmp(&a.0));
        let cols = (opt.abreast as usize).min(internal.len()).max(1);
        let mut len = vec![0.0_f64; cols];
        let mut wid = vec![0.0_f64; cols];
        for (i, (l, d)) in internal.iter().enumerate() {
            len[i % cols] += l * (1.0 + opt.clearance);
            wid[i % cols] = wid[i % cols].max(d * (1.0 + opt.clearance));
        }
        r.bay_length = len.iter().cloned().fold(0.0, f64::max);
        r.bay_width = wid.iter().sum();
        r.bay_height = internal.iter().map(|x| x.1).fold(0.0, f64::max) * (1.0 + opt.clearance);
        r.bay_volume = r.bay_length * r.bay_width * r.bay_height;
    }
    r
}

/// Plain-text table for the CLI. `s_ref` (m2) is the wing area, when known, for the CD0 increment.
pub fn format_table(stores: &[Store], opt: &StoreOptions, s_ref: Option<f64>) -> String {
    use std::fmt::Write;
    let r = size(stores, opt);
    let mut o = String::from("Stores and weapons bay\n");
    for s in stores {
        let _ = writeln!(
            o,
            "  {:<16} x{:<3} {:>8.1} kg  {:.2} m x {:.3} m  {:?}",
            s.name, s.count, s.mass.0, s.length.0, s.diameter.0, s.carriage
        );
    }
    let _ = writeln!(
        o,
        "  total mass {:.0} kg (internal {:.0}, external {:.0})",
        r.total_mass, r.internal_mass, r.external_mass
    );
    if r.internal_count > 0 {
        let _ = writeln!(
            o,
            "  internal bay {:.2} m long x {:.2} m wide x {:.2} m high = {:.2} m3",
            r.bay_length, r.bay_width, r.bay_height, r.bay_volume
        );
    }
    if r.external_count > 0 {
        let _ = write!(o, "  external drag area D/q {:.3} m2", r.external_drag_area);
        if let Some(s) = s_ref {
            let _ = write!(
                o,
                " -> delta CD0 {:.4} (wing area {:.1} m2)",
                r.delta_cd0(s),
                s
            );
        }
        o.push('\n');
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(name: &str, n: u32, c: Carriage) -> Store {
        known(name).unwrap().to_store(n, c)
    }

    #[test]
    fn lookup_ignores_case_and_hyphens() {
        assert_eq!(known("aim120c").unwrap().name, "AIM-120C");
        assert_eq!(known("mk 82").unwrap().name, "Mk-82");
        assert!(known("nope").is_none());
    }

    #[test]
    fn bay_for_four_amraams_two_abreast() {
        let o = StoreOptions {
            abreast: 2,
            ..Default::default()
        };
        let r = size(&[st("AIM-120C", 4, Carriage::Internal)], &o);
        // two per column: length 2 * 3.66 * 1.1, width 2 * 0.178 * 1.1
        assert!((r.bay_length - 2.0 * 3.66 * 1.1).abs() < 1e-9);
        assert!((r.bay_width - 2.0 * 0.178 * 1.1).abs() < 1e-9);
        assert!((r.bay_height - 0.178 * 1.1).abs() < 1e-9);
        assert!((r.total_mass - 608.0).abs() < 1e-9);
        assert_eq!(r.external_drag_area, 0.0);
    }

    #[test]
    fn external_drag_scales_with_count_and_area() {
        let o = StoreOptions::default();
        let one = size(&[st("Mk-82", 1, Carriage::External)], &o);
        let six = size(&[st("Mk-82", 6, Carriage::External)], &o);
        assert!((six.external_drag_area - 6.0 * one.external_drag_area).abs() < 1e-12);
        let a = std::f64::consts::FRAC_PI_4 * 0.273_f64.powi(2);
        assert!((one.external_drag_area - (0.30 * a * 1.15 + 0.01)).abs() < 1e-12);
        assert!((one.delta_cd0(30.0) - one.external_drag_area / 30.0).abs() < 1e-15);
        assert_eq!(one.bay_volume, 0.0);
    }

    #[test]
    fn validation_rejects_bad_input() {
        let o = StoreOptions::default();
        let mut s = st("Mk-82", 1, Carriage::External);
        assert!(validate(&[s.clone()], &o).is_ok());
        s.count = 0;
        assert!(validate(&[s.clone()], &o).is_err());
        s.count = 1;
        s.mass = Qty(-1.0);
        assert!(validate(&[s], &o).is_err());
        let bad = StoreOptions {
            abreast: 0,
            ..Default::default()
        };
        assert!(validate(&[], &bad).is_err());
    }
}
