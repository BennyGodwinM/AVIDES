//! High-lift system CLmax and flap drag buildup (conceptual level).
//!
//! `[high_lift]` replaces the typed-in `aero.cl_max_takeoff`, `aero.cl_max_landing` and the flap
//! part of `aero.delta_cd0_takeoff` when `from_high_lift = true` (default off, so existing
//! projects are unchanged). Sources: Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed.
//!
//! * Clean wing CLmax from the section CLmax, Eq. 12.15: `CLmax = 0.9 clmax cos(sweep c/4)`.
//! * Flap and leading-edge device increment, Eq. 12.21 with Table 12.2:
//!   `dCLmax = 0.9 dclmax (Sflapped/Sref) cos(sweep hinge line)`; `dclmax` is 0.9 plain and
//!   split, 1.3 slotted, `1.3 c'/c` Fowler, `1.6 c'/c` double slotted, `1.9 c'/c` triple
//!   slotted; leading edge: fixed slot 0.2, LE flap 0.3, Kruger 0.3, slat `0.4 c'/c`. The book
//!   says takeoff settings give about 60 to 80 % of the landing increment.
//! * Zero-lift angle shift, Eq. 12.22, with -15 deg (landing) and -10 deg (takeoff) 2-D values.
//! * Flap profile drag, Eq. 12.61: `dCD0 = F_flap (cf/c) (Sflapped/Sref) (delta - 10)`,
//!   `F_flap` 0.0144 plain and split, 0.0074 slotted types, delta in degrees (zero below 10 deg).
//! * Flap induced drag, Eq. 12.62: `dCDi = k_f^2 dCL^2 cos(sweep c/4)`, `k_f` 0.14 for full-span
//!   and 0.28 for half-span flaps (linear in between). Reported only: the constraint polar
//!   carries `delta_cd0_takeoff`, not a flap-dependent K1.
//!
//! Eq. 12.61 and 12.62 are image-only in the library's text layer and the page PDF is not in
//! the library, so their forms are from memory of the book (the constants and the flap
//! deflections quoted around them are in the text and match). Typical optimum flap angles and
//! the takeoff deflection scaling `sqrt(min(delta/delta_opt, 1))` (which lands in Raymer's
//! 60 to 80 % band for ordinary takeoff settings) are placeholders, not book values.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlapType {
    None,
    Plain,
    Split,
    #[default]
    Slotted,
    Fowler,
    DoubleSlotted,
    TripleSlotted,
}

impl FlapType {
    /// Table 12.2 section increment `dclmax` (landing setting).
    fn dclmax(self, ce: f64) -> f64 {
        match self {
            FlapType::None => 0.0,
            FlapType::Plain | FlapType::Split => 0.9,
            FlapType::Slotted => 1.3,
            FlapType::Fowler => 1.3 * ce,
            FlapType::DoubleSlotted => 1.6 * ce,
            FlapType::TripleSlotted => 1.9 * ce,
        }
    }
    /// Typical optimum landing deflection, deg (placeholder, after the ranges in Raymer p. 452 and Torenbeek Table 7-2).
    fn delta_opt(self) -> f64 {
        match self {
            FlapType::None => 1.0,
            FlapType::Plain | FlapType::Split => 60.0,
            FlapType::Slotted | FlapType::Fowler => 40.0,
            FlapType::DoubleSlotted | FlapType::TripleSlotted => 50.0,
        }
    }
    /// `F_flap` of Eq. 12.61.
    fn f_flap(self) -> f64 {
        match self {
            FlapType::Plain | FlapType::Split => 0.0144,
            _ => 0.0074,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeDevice {
    #[default]
    None,
    FixedSlot,
    LeFlap,
    Kruger,
    Slat,
}

impl LeDevice {
    fn dclmax(self, ce: f64) -> f64 {
        match self {
            LeDevice::None => 0.0,
            LeDevice::FixedSlot => 0.2,
            LeDevice::LeFlap | LeDevice::Kruger => 0.3,
            LeDevice::Slat => 0.4 * ce,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HighLift {
    /// When true the buildup replaces `aero.cl_max_takeoff`/`cl_max_landing` and adds the flap drag to `delta_cd0_takeoff`.
    #[serde(default)]
    pub from_high_lift: bool,
    #[serde(default)]
    pub flap_type: FlapType,
    /// Flap chord over wing chord, cf/c.
    #[serde(default = "d_cf")]
    pub flap_chord_ratio: f64,
    /// Flap span over wing span; the flapped wing area fraction defaults to this (rectangular-wing approximation).
    #[serde(default = "d_span")]
    pub flap_span_fraction: f64,
    /// Flapped wing area over reference area, Sflapped/Sref (Raymer Fig. 12.21); default `flap_span_fraction`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flapped_area_fraction: Option<f64>,
    #[serde(default = "d_to")]
    pub deflection_takeoff_deg: f64,
    #[serde(default = "d_ldg")]
    pub deflection_landing_deg: f64,
    /// Extended-chord ratio c'/c of Fowler, double and triple slotted flaps and of slats (placeholder 1.2).
    #[serde(default = "d_ce")]
    pub extended_chord_ratio: f64,
    #[serde(default)]
    pub le_device: LeDevice,
    /// Wing area fraction covered by the leading-edge device; default the flapped area fraction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub le_span_fraction: Option<f64>,
    /// Quarter-chord sweep, deg.
    #[serde(default)]
    pub sweep_deg: f64,
    /// Flap hinge-line sweep, deg; default `sweep_deg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hinge_sweep_deg: Option<f64>,
    /// Airfoil section CLmax; when given the clean wing CLmax is `0.9 clmax cos(sweep)` (Eq. 12.15) instead of `aero.cl_max_clean`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cl_max_section: Option<f64>,
}

fn d_cf() -> f64 {
    0.25
}
fn d_span() -> f64 {
    0.6
}
fn d_to() -> f64 {
    20.0
}
fn d_ldg() -> f64 {
    40.0
}
fn d_ce() -> f64 {
    1.2
}

impl Default for HighLift {
    fn default() -> Self {
        HighLift {
            from_high_lift: false,
            flap_type: FlapType::Slotted,
            flap_chord_ratio: d_cf(),
            flap_span_fraction: d_span(),
            flapped_area_fraction: None,
            deflection_takeoff_deg: d_to(),
            deflection_landing_deg: d_ldg(),
            extended_chord_ratio: d_ce(),
            le_device: LeDevice::None,
            le_span_fraction: None,
            sweep_deg: 0.0,
            hinge_sweep_deg: None,
            cl_max_section: None,
        }
    }
}

/// Result of the buildup.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Buildup {
    pub cl_max_clean: f64,
    pub flap_dcl_max_takeoff: f64,
    pub flap_dcl_max_landing: f64,
    pub le_dcl_max: f64,
    pub cl_max_takeoff: f64,
    pub cl_max_landing: f64,
    /// Flap profile drag, Eq. 12.61, referenced to wing area.
    pub flap_cd0_takeoff: f64,
    pub flap_cd0_landing: f64,
    /// Flap induced drag at the flap lift increment, Eq. 12.62 (report only).
    pub flap_cdi_takeoff: f64,
    pub flap_cdi_landing: f64,
    /// Shift of the zero-lift angle, Eq. 12.22, deg (negative).
    pub dalpha0_takeoff_deg: f64,
    pub dalpha0_landing_deg: f64,
}

impl HighLift {
    pub fn area_fraction(&self) -> f64 {
        self.flapped_area_fraction
            .unwrap_or(self.flap_span_fraction)
    }

    pub fn check(&self) -> Result<(), String> {
        let fr = |k: &str, v: f64, lo: f64, hi: f64| {
            if v.is_finite() && v >= lo && v <= hi {
                Ok(())
            } else {
                Err(format!("[high_lift] {k} = {v} must be in [{lo}, {hi}]"))
            }
        };
        fr("flap_chord_ratio", self.flap_chord_ratio, 0.05, 0.5)?;
        fr("flap_span_fraction", self.flap_span_fraction, 0.0, 1.0)?;
        fr("flapped_area_fraction", self.area_fraction(), 0.0, 1.0)?;
        fr(
            "le_span_fraction",
            self.le_span_fraction.unwrap_or(self.area_fraction()),
            0.0,
            1.0,
        )?;
        fr(
            "deflection_takeoff_deg",
            self.deflection_takeoff_deg,
            0.0,
            90.0,
        )?;
        fr(
            "deflection_landing_deg",
            self.deflection_landing_deg,
            0.0,
            90.0,
        )?;
        fr("extended_chord_ratio", self.extended_chord_ratio, 1.0, 1.6)?;
        fr("sweep_deg", self.sweep_deg, -60.0, 60.0)?;
        fr(
            "hinge_sweep_deg",
            self.hinge_sweep_deg.unwrap_or(self.sweep_deg),
            -60.0,
            60.0,
        )?;
        if let Some(c) = self.cl_max_section {
            fr("cl_max_section", c, 0.3, 3.0)?;
        }
        Ok(())
    }

    /// Takeoff scaling of the landing increment (placeholder, see the module notes).
    fn deflection_factor(&self, delta: f64) -> f64 {
        (delta / self.flap_type.delta_opt()).clamp(0.0, 1.0).sqrt()
    }

    fn flap_cd0(&self, delta: f64) -> f64 {
        if self.flap_type == FlapType::None {
            return 0.0;
        }
        self.flap_type.f_flap()
            * self.flap_chord_ratio
            * self.area_fraction()
            * (delta - 10.0).max(0.0)
    }

    fn flap_cdi(&self, dcl: f64) -> f64 {
        // k_f: 0.14 full span, 0.28 half span, linear between (and beyond, capped at 0.42).
        let kf = (0.14 + (1.0 - self.flap_span_fraction) * 0.28).clamp(0.14, 0.42);
        kf * kf * dcl * dcl * self.sweep_deg.to_radians().cos()
    }

    /// The buildup, given the project's clean CLmax (used unless `cl_max_section` is set).
    pub fn buildup(&self, cl_max_clean_aero: f64) -> Buildup {
        let cos_c4 = self.sweep_deg.to_radians().cos();
        let cos_hl = self
            .hinge_sweep_deg
            .unwrap_or(self.sweep_deg)
            .to_radians()
            .cos();
        let clean = self
            .cl_max_section
            .map_or(cl_max_clean_aero, |c| 0.9 * c * cos_c4);
        let ce = self.extended_chord_ratio;
        let sf = self.area_fraction();
        let full = 0.9 * self.flap_type.dclmax(ce) * sf * cos_hl;
        let at = |delta: f64| {
            if delta > 0.0 {
                full * self.deflection_factor(delta)
            } else {
                0.0
            }
        };
        let (dl, dt) = (
            at(self.deflection_landing_deg),
            at(self.deflection_takeoff_deg),
        );
        let sle = self.le_span_fraction.unwrap_or(sf);
        let le = 0.9 * self.le_device.dclmax(ce) * sle * cos_hl;
        let dalpha = |delta: f64| {
            if self.flap_type == FlapType::None || delta <= 0.0 {
                0.0
            } else {
                // Eq. 12.22 with -15 deg (landing) and -10 deg (takeoff) section values
                let two_d = if delta >= self.deflection_landing_deg {
                    -15.0
                } else {
                    -10.0
                };
                two_d * sf * cos_hl
            }
        };
        Buildup {
            cl_max_clean: clean,
            flap_dcl_max_takeoff: dt,
            flap_dcl_max_landing: dl,
            le_dcl_max: le,
            cl_max_takeoff: clean + dt + le,
            cl_max_landing: clean + dl + le,
            flap_cd0_takeoff: self.flap_cd0(self.deflection_takeoff_deg),
            flap_cd0_landing: self.flap_cd0(self.deflection_landing_deg),
            flap_cdi_takeoff: self.flap_cdi(dt),
            flap_cdi_landing: self.flap_cdi(dl),
            dalpha0_takeoff_deg: dalpha(self.deflection_takeoff_deg),
            dalpha0_landing_deg: dalpha(self.deflection_landing_deg),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slotted_landing_matches_hand_calc() {
        // 0.9 * 1.3 * 0.6 * cos 0 = 0.702 at the optimum deflection
        let b = HighLift::default().buildup(1.4);
        assert!((b.flap_dcl_max_landing - 0.702).abs() < 1e-12);
        // takeoff at 20 of 40 deg: sqrt(0.5) of that, inside Raymer's 60-80 % band
        let r = b.flap_dcl_max_takeoff / b.flap_dcl_max_landing;
        assert!((0.6..=0.8).contains(&r), "{r}");
        assert!((b.cl_max_landing - 2.102).abs() < 1e-12);
    }

    #[test]
    fn flap_drag_eq_12_61() {
        let b = HighLift::default().buildup(1.4);
        // 0.0074 * 0.25 * 0.6 * (40 - 10)
        assert!((b.flap_cd0_landing - 0.0074 * 0.25 * 0.6 * 30.0).abs() < 1e-12);
        let h = HighLift {
            deflection_takeoff_deg: 8.0,
            ..Default::default()
        };
        assert_eq!(h.buildup(1.4).flap_cd0_takeoff, 0.0);
    }

    #[test]
    fn section_clmax_and_sweep() {
        let h = HighLift {
            cl_max_section: Some(1.6),
            sweep_deg: 30.0,
            ..Default::default()
        };
        let b = h.buildup(9.0);
        assert!((b.cl_max_clean - 0.9 * 1.6 * 30f64.to_radians().cos()).abs() < 1e-12);
        assert!(b.flap_dcl_max_landing < 0.702);
    }

    #[test]
    fn no_flap_no_increment() {
        let h = HighLift {
            flap_type: FlapType::None,
            ..Default::default()
        };
        let b = h.buildup(1.5);
        assert_eq!(
            (b.cl_max_takeoff, b.cl_max_landing, b.flap_cd0_landing),
            (1.5, 1.5, 0.0)
        );
    }

    #[test]
    fn slat_adds_increment() {
        let h = HighLift {
            le_device: LeDevice::Slat,
            ..Default::default()
        };
        assert!((h.buildup(1.4).le_dcl_max - 0.9 * 0.4 * 1.2 * 0.6).abs() < 1e-12);
    }
}
