//! Tier 2 drag polar buildup (component method).
//!
//! Zero-lift drag from the sum of flat-plate skin friction, form factor and interference per
//! component, plus leakage/protuberance and miscellaneous drag; induced drag from Raymer's
//! empirical Oswald efficiency; compressibility drag from the Korn equation with Lock's
//! wave-drag rise. Sources (Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed.):
//!
//! * Flat-plate skin friction, Eqs. 12.26 (laminar) and 12.27 (turbulent with Mach correction).
//! * Rough-skin cutoff Reynolds number, Eqs. 12.28 and 12.29 with Table 12.5 roughness.
//! * Form factors, Eqs. 12.30 (wing, tail, pylon), 12.31 (fuselage and smooth canopy),
//!   12.32 and 12.33 (nacelle and smooth store). Eq. 12.31 is garbled in the OCR text of the
//!   book; the 6th edition form `0.9 + 5/f^1.5 + f/400` is from memory and the 5th edition
//!   form `1 + 60/f^3 + f/400`, quoted in the book's footnote, is available as an option.
//! * Wing wetted area, Eqs. 7.11 and 7.12; Oswald efficiency, Eqs. 12.47 to 12.49.
//! * Leakage and protuberance drag as a fraction of parasite drag (Table 12.8, user input).
//! * Korn equation drag-divergence Mach with Lock's `20 (M - Mcrit)^4` wave drag ramp
//!   (Malone and Mason 1995; these two constants are not in the library text).
//!
//! All inputs are SI. The module is standalone: it returns a [`DragPolar`] (`cd0`, `k1`, and a
//! wave-drag function) that callers can use in place of the user-entered polar.

use crate::atmosphere::isa_offset;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const FT: f64 = 0.3048;

/// Form factor family of a component.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "form")]
pub enum Shape {
    /// Wing, tail, strut or pylon, Eq. 12.30. `xc_max` is the chordwise position of maximum
    /// thickness (about 0.3 low speed, 0.5 high speed); `sweep_max_t_deg` is the sweep of that line.
    Lifting {
        tc: f64,
        xc_max: f64,
        sweep_max_t_deg: f64,
    },
    /// Fuselage or smooth canopy, Eq. 12.31, from the fineness ratio `length / equivalent diameter`.
    Fuselage {
        fineness: f64,
        #[serde(default)]
        legacy_form_factor: bool,
    },
    /// Nacelle or smooth external store, Eqs. 12.32 and 12.33.
    Nacelle { fineness: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DragComponent {
    pub name: String,
    #[serde(flatten)]
    pub shape: Shape,
    /// Wetted area, m2.
    pub s_wet: f64,
    /// Characteristic length: mean aerodynamic chord for lifting surfaces, overall length for bodies, m.
    pub length: f64,
    /// Interference factor Q (1.0 for a clean fuselage or wing; about 1.04 to 1.5 for tails and nacelles).
    #[serde(default = "one")]
    pub q: f64,
    /// Fraction of the surface with laminar flow (0 to 1).
    #[serde(default)]
    pub laminar: f64,
}

fn one() -> f64 {
    1.0
}

/// Skin roughness `k` in metres (Table 12.5), `None` for a smooth plate.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Roughness(pub f64);

impl Roughness {
    pub const CAMOUFLAGE_PAINT: Roughness = Roughness(1.015e-5);
    pub const SMOOTH_PAINT: Roughness = Roughness(0.634e-5);
    pub const PRODUCTION_SHEET_METAL: Roughness = Roughness(0.405e-5);
    pub const POLISHED_SHEET_METAL: Roughness = Roughness(0.152e-5);
    pub const SMOOTH_COMPOSITE: Roughness = Roughness(0.052e-5);
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DragBuildup {
    pub components: Vec<DragComponent>,
    /// Miscellaneous drag as D/q areas, m2 (flaps, gear, stores; Figs. 12.24 to 12.26).
    #[serde(default)]
    pub misc_d_over_q: f64,
    /// Leakage and protuberance drag as a fraction of the parasite drag (Table 12.8: 0.02 to 0.05 typical).
    #[serde(default)]
    pub leakage_fraction: f64,
    #[serde(default)]
    pub roughness: Option<Roughness>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComponentDrag {
    pub name: String,
    pub reynolds: f64,
    pub cf: f64,
    pub form_factor: f64,
    /// Contribution to CD0, referenced to the wing area.
    pub cd0: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParasiteDrag {
    pub components: Vec<ComponentDrag>,
    pub misc: f64,
    pub leakage: f64,
    pub cd0: f64,
}

/// Laminar flat-plate skin friction, Eq. 12.26.
pub fn cf_laminar(re: f64) -> f64 {
    1.328 / re.sqrt()
}

/// Turbulent flat-plate skin friction with Mach correction, Eq. 12.27.
pub fn cf_turbulent(re: f64, mach: f64) -> f64 {
    0.455 / (re.log10().powf(2.58) * (1.0 + 0.144 * mach * mach).powf(0.65))
}

/// Cutoff Reynolds number for a rough skin, Eqs. 12.28 (subsonic) and 12.29 (transonic or supersonic).
pub fn re_cutoff(length: f64, k: f64, mach: f64) -> f64 {
    let r = length / k;
    if mach < 0.9 {
        38.21 * r.powf(1.053)
    } else {
        44.62 * r.powf(1.053) * mach.powf(1.16)
    }
}

/// Form factor of a component.
pub fn form_factor(shape: &Shape, mach: f64) -> f64 {
    match *shape {
        Shape::Lifting {
            tc,
            xc_max,
            sweep_max_t_deg,
        } => {
            let cs = (sweep_max_t_deg * PI / 180.0).cos();
            (1.0 + 0.6 / xc_max * tc + 100.0 * tc.powi(4))
                * (1.34 * mach.max(0.0).powf(0.18) * cs.powf(0.28)).max(1.0)
        }
        Shape::Fuselage {
            fineness: f,
            legacy_form_factor,
        } => {
            if legacy_form_factor {
                1.0 + 60.0 / f.powi(3) + f / 400.0
            } else {
                0.9 + 5.0 / f.powf(1.5) + f / 400.0
            }
        }
        Shape::Nacelle { fineness: f } => 1.0 + 0.35 / f,
    }
}

/// Equivalent fineness ratio `f = l / sqrt(4/pi * Amax)`, Eq. 12.33.
pub fn fineness_ratio(length: f64, a_max: f64) -> f64 {
    length / (4.0 / PI * a_max).sqrt()
}

/// Wetted area of an exposed wing or tail panel, Eqs. 7.11 and 7.12. `tc_root` is the root
/// thickness ratio, `taper` the taper ratio, `tau` = tc_tip / tc_root.
pub fn wing_wetted_area(s_exposed: f64, tc_root: f64, taper: f64, tau: f64) -> f64 {
    if tc_root > 0.05 {
        2.0 * s_exposed * (1.0 + 0.25 * tc_root * (1.0 + tau * taper) / (1.0 + taper))
    } else {
        s_exposed * (1.977 + 0.52 * tc_root)
    }
}

impl DragBuildup {
    /// Parasite drag at a flight condition. `s_ref` is the wing reference area (m2).
    pub fn parasite(&self, s_ref: f64, mach: f64, altitude_m: f64, delta_isa: f64) -> ParasiteDrag {
        let a = isa_offset(altitude_m, delta_isa);
        let v = mach * a.sound_speed;
        let mu = 1.458e-6 * a.temperature.powf(1.5) / (a.temperature + 110.4);
        let mut sum = 0.0;
        let mut out = Vec::new();
        for c in &self.components {
            let mut re = a.density * v * c.length / mu;
            if let Some(Roughness(k)) = self.roughness {
                re = re.min(re_cutoff(c.length, k, mach));
            }
            let cf = c.laminar * cf_laminar(re) + (1.0 - c.laminar) * cf_turbulent(re, mach);
            let ff = form_factor(&c.shape, mach);
            let cd0 = cf * ff * c.q * c.s_wet / s_ref;
            sum += cd0;
            out.push(ComponentDrag {
                name: c.name.clone(),
                reynolds: re,
                cf,
                form_factor: ff,
                cd0,
            });
        }
        let misc = self.misc_d_over_q / s_ref;
        let leakage = self.leakage_fraction * (sum + misc);
        ParasiteDrag {
            components: out,
            misc,
            leakage,
            cd0: sum + misc + leakage,
        }
    }
}

/// Lowest Oswald efficiency used: Raymer (6th ed., p. 444, Eq. 12.47 text) says `e` "is typically
/// between 0.7 and 0.85", so a lower value is taken as the formula leaving its validity range.
pub const OSWALD_E_FLOOR: f64 = 0.7;

/// Raymer's raw empirical Oswald efficiency, Eqs. 12.48 (straight) and 12.49 (swept, LE sweep >= 30 deg),
/// interpolated linearly in sweep between 0 and 30 deg. Not valid for sailplane aspect ratios and
/// falls far below real aircraft for swept wings of moderate aspect ratio (A = 10, 35 deg gives 0.41).
pub fn oswald_efficiency_raw(aspect_ratio: f64, le_sweep_deg: f64) -> f64 {
    let lam = le_sweep_deg.abs();
    let x = 1.0 - 0.045 * aspect_ratio.powf(0.68);
    let straight = 1.78 * x - 0.64;
    let swept = 4.61 * x * (lam * PI / 180.0).cos().powf(0.15) - 3.1;
    if lam >= 30.0 {
        swept
    } else {
        let t = lam / 30.0;
        (1.0 - t) * straight + t * swept
    }
}

/// Oswald efficiency used by the buildup: the raw Raymer value, but never below [`OSWALD_E_FLOOR`].
pub fn oswald_efficiency(aspect_ratio: f64, le_sweep_deg: f64) -> f64 {
    oswald_efficiency_raw(aspect_ratio, le_sweep_deg).max(OSWALD_E_FLOOR)
}

/// A warning when the Raymer formula was outside its range for this planform and the floor was applied.
pub fn oswald_note(aspect_ratio: f64, le_sweep_deg: f64) -> Option<String> {
    let raw = oswald_efficiency_raw(aspect_ratio, le_sweep_deg);
    (raw < OSWALD_E_FLOOR).then(|| {
        format!(
            "Induced drag: Raymer's Oswald formula (Eqs. 12.48/12.49) gives e = {raw:.2} for A = {aspect_ratio:.1}, LE sweep {:.0} deg, which is below the typical 0.7 to 0.85 (Raymer p. 444) and outside its valid range; e = {OSWALD_E_FLOOR} was used. Enter your own `k1` in [aero] if you know the planform better.",
            le_sweep_deg.abs()
        )
    })
}

/// Induced-drag factor `K1 = 1 / (pi A e)` (Eq. 12.47).
pub fn k1(aspect_ratio: f64, le_sweep_deg: f64) -> f64 {
    1.0 / (PI * aspect_ratio * oswald_efficiency(aspect_ratio, le_sweep_deg))
}

/// Korn drag-divergence Mach number: `kappa / cos L - (t/c) / cos^2 L - CL / (10 cos^3 L)`.
pub fn mach_drag_divergence(kappa: f64, tc: f64, sweep_deg: f64, cl: f64) -> f64 {
    let c = (sweep_deg * PI / 180.0).cos();
    kappa / c - tc / (c * c) - cl / (10.0 * c.powi(3))
}

/// Critical Mach number below the drag-divergence Mach number (Lock): `Mdd - (0.1/80)^(1/3)`.
pub fn mach_critical(mdd: f64) -> f64 {
    mdd - (0.1_f64 / 80.0).cbrt()
}

/// Highest Mach number at which the transonic ramp `20 (M - Mcrit)^4` is evaluated. It is a fit to
/// the drag rise through the transonic range (Malone and Mason 1995; it is not in the book library,
/// so the limit is a modelling guard, not a quoted value): left unbounded it gives CDw = 0.17 at
/// M 1.2 and 29 at M 2 for a swept thin wing, which is not physical. Above this Mach number the value
/// is held, so the term is a floor on the true drag; use the supersonic tier (`[supersonic]`) there.
pub const WAVE_MODEL_MAX_MACH: f64 = 1.05;

/// Wave-drag coefficient, `20 (M - Mcrit)^4` above the critical Mach number, zero below. Mach is
/// held at [`WAVE_MODEL_MAX_MACH`] above that value.
pub fn wave_drag(mach: f64, kappa: f64, tc: f64, sweep_deg: f64, cl: f64) -> f64 {
    let mach = mach.min(WAVE_MODEL_MAX_MACH);
    let mcrit = mach_critical(mach_drag_divergence(kappa, tc, sweep_deg, cl));
    if mach > mcrit {
        20.0 * (mach - mcrit).powi(4)
    } else {
        0.0
    }
}

/// Drag polar `CD = CD0 + K1 CL^2` assembled from a buildup; [`DragPolar::cd_at_mach`] adds the
/// wave term `CDwave` when the wing's Korn parameters are given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragPolar {
    pub cd0: f64,
    pub k1: f64,
}

impl DragPolar {
    /// Subsonic drag without the wave term: `CD0 + K1 CL^2`.
    pub fn cd(&self, cl: f64) -> f64 {
        self.cd0 + self.k1 * cl * cl
    }

    /// Drag including the transonic wave term of [`wave_drag`] at `mach` for a wing with Korn airfoil
    /// factor `kappa` (about 0.95 for supercritical sections, Torenbeek 2013 Eq. 10.46), thickness ratio `tc` and
    /// quarter-chord sweep.
    pub fn cd_at_mach(&self, cl: f64, mach: f64, kappa: f64, tc: f64, sweep_deg: f64) -> f64 {
        self.cd(cl) + wave_drag(mach, kappa, tc, sweep_deg, cl)
    }
}

/// Inputs of the trim-drag estimate, all referred to the wing: `S`, mean chord `c`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrimInputs {
    /// Wing induced-drag factor `K1 = 1 / (pi A e)`.
    pub k1_wing: f64,
    /// CG aft of the wing aerodynamic centre, in wing mean chords, `(x_cg - x_ac) / c` (positive aft).
    pub cg_behind_ac: f64,
    /// Wing (plus fuselage) pitching moment about its aerodynamic centre, `Cm_ac` (negative for cambered sections).
    pub cm_ac: f64,
    /// Tail arm from the CG to the tail aerodynamic centre, in wing mean chords.
    pub tail_arm: f64,
    /// Tail area over wing area, `S_t / S`.
    pub tail_area_ratio: f64,
    /// Tail induced-drag factor `1 / (pi A_t e_t)` on the tail's own area and lift coefficient.
    pub k_tail: f64,
}

/// Trim drag increment `Delta CD` at lift coefficient `cl` (wing reference area) from the balance
/// of moments about the CG (Raymer 6th ed., Sec. 12.6 "Trim Drag" and Ch. 16): the tail lift
/// `CL_t S_t/S = (CL h - Cm_ac) / l_t` (h = CG behind the aerodynamic centre, `l_t` the tail arm, both
/// in mean chords) is carried by the tail, so the wing flies at `CL - CL_t S_t/S`; the increment is
/// the wing induced drag change plus the tail's own induced drag,
/// `K1 (CL - CLt)^2 + k_t CLt^2 (S/S_t) - K1 CL^2`. A tail download (`CLt < 0`) raises the wing lift
/// and the drag. The deflected-surface parasite drag and the downwash tilt of the tail force
/// (which reduces trim drag slightly) are not included.
pub fn trim_drag(cl: f64, t: &TrimInputs) -> f64 {
    let clt = (cl * t.cg_behind_ac - t.cm_ac) / t.tail_arm;
    let clw = cl - clt;
    t.k1_wing * (clw * clw - cl * cl) + t.k_tail * clt * clt / t.tail_area_ratio
}

/// Complete polar at a condition: parasite drag from the buildup, K1 from the wing planform.
pub fn polar(
    b: &DragBuildup,
    s_ref: f64,
    aspect_ratio: f64,
    le_sweep_deg: f64,
    mach: f64,
    altitude_m: f64,
) -> DragPolar {
    DragPolar {
        cd0: b.parasite(s_ref, mach, altitude_m, 0.0).cd0,
        k1: k1(aspect_ratio, le_sweep_deg),
    }
}

/// The project's `[aero_buildup]` table: a drag buildup evaluated once at a reference condition
/// (normally cruise) that replaces the user-entered `cd0` and `k1`. Component wetted areas
/// (`s_wet`) and `misc_d_over_q` are **ratios to the wing area**, so the polar does not depend
/// on the weight closure; lengths are metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AeroBuildupSpec {
    #[serde(flatten)]
    pub buildup: DragBuildup,
    pub mach: f64,
    #[serde(default)]
    pub altitude_m: f64,
    pub aspect_ratio: f64,
    #[serde(default)]
    pub le_sweep_deg: f64,
}

impl AeroBuildupSpec {
    pub fn polar(&self) -> DragPolar {
        polar(
            &self.buildup,
            1.0,
            self.aspect_ratio,
            self.le_sweep_deg,
            self.mach,
            self.altitude_m,
        )
    }
}

/// Conversion helper for callers that hold book (foot) lengths.
pub fn ft(x: f64) -> f64 {
    x * FT
}

#[cfg(test)]
mod tests {
    #[test]
    fn trim_drag_hand_calc() {
        // CL 0.5, CG 0.05 c behind the ac, Cm_ac -0.05, tail arm 3 c:
        // CLt S_t/S = (0.5 * 0.05 + 0.05) / 3 = 0.025 (up-load), wing CL 0.475.
        // K1 = 0.05: 0.05 (0.475^2 - 0.5^2) = 0.05 (0.225625 - 0.25) = -0.00121875.
        // Tail: k_t = 0.08, S_t/S = 0.2, CLt_t = 0.125: 0.08 * 0.025^2 / 0.2 = 0.00025.
        let t = TrimInputs {
            k1_wing: 0.05,
            cg_behind_ac: 0.05,
            cm_ac: -0.05,
            tail_arm: 3.0,
            tail_area_ratio: 0.2,
            k_tail: 0.08,
        };
        assert!((trim_drag(0.5, &t) - (-0.00121875 + 0.00025)).abs() < 1e-12);
        // A tail download (CG far forward) costs drag: h = -0.2, Cm_ac 0 -> CLt = -0.0333.
        let down = TrimInputs {
            cg_behind_ac: -0.2,
            cm_ac: 0.0,
            ..t
        };
        assert!(trim_drag(0.5, &down) > 0.0);
    }

    #[test]
    fn cd_at_mach_adds_hand_computed_wave_drag() {
        // t/c 0.10, no sweep, CL 0.5, kappa 0.87: Mdd = 0.87 - 0.10 - 0.05 = 0.72,
        // Mcrit = 0.72 - (0.1/80)^(1/3) = 0.72 - 0.10772 = 0.61228, CDw(M 0.8) = 20 (0.18772)^4.
        let p = DragPolar {
            cd0: 0.02,
            k1: 0.05,
        };
        let cdw = 20.0 * (0.8_f64 - (0.72 - (0.1_f64 / 80.0).cbrt())).powi(4);
        assert!((cdw - 0.02484).abs() < 1e-4);
        let cd = p.cd_at_mach(0.5, 0.8, 0.87, 0.10, 0.0);
        assert!((cd - (p.cd(0.5) + cdw)).abs() < 1e-12);
        // Below the critical Mach number the wave term vanishes.
        assert_eq!(p.cd_at_mach(0.5, 0.5, 0.87, 0.10, 0.0), p.cd(0.5));
    }

    use super::*;

    #[test]
    fn spec_loads_from_toml_and_matches_polar() {
        let t = include_str!("../../../examples/aero_buildup_fighter.toml");
        let p = crate::project::Project::from_toml(t).unwrap();
        let a = p.effective_aero();
        let pol = p.aero_buildup.as_ref().unwrap().polar();
        assert_eq!((a.cd0, a.k1), (pol.cd0, pol.k1));
        assert!(a.cd0 > 0.012 && a.cd0 < 0.04, "{}", a.cd0);
        assert!(a.cd0 != p.aero.cd0);
    }

    #[test]
    fn flat_plate_matches_hand_values() {
        // Re = 1e7, M = 0: 0.455 / 7^2.58
        assert!((cf_turbulent(1e7, 0.0) - 0.455 / 7f64.powf(2.58)).abs() < 1e-12);
        assert!((cf_laminar(1e6) - 0.001328).abs() < 1e-12);
        // Mach correction lowers Cf.
        assert!(cf_turbulent(1e7, 0.8) < cf_turbulent(1e7, 0.0));
    }

    #[test]
    fn form_factors() {
        let w = Shape::Lifting {
            tc: 0.12,
            xc_max: 0.3,
            sweep_max_t_deg: 0.0,
        };
        let ff = form_factor(&w, 0.0);
        assert!((ff - (1.0 + 0.6 / 0.3 * 0.12 + 100.0 * 0.12f64.powi(4))).abs() < 1e-12);
        let f = Shape::Fuselage {
            fineness: 8.0,
            legacy_form_factor: true,
        };
        assert!((form_factor(&f, 0.3) - (1.0 + 60.0 / 512.0 + 0.02)).abs() < 1e-12);
        assert!((form_factor(&Shape::Nacelle { fineness: 5.0 }, 0.3) - 1.07).abs() < 1e-12);
    }

    #[test]
    fn oswald_matches_raymer_example_range() {
        // A = 8, straight wing: 1.78 (1 - 0.045 8^0.68) - 0.64 = 0.811 (Raymer Eq. 12.48)
        let e = oswald_efficiency(8.0, 0.0);
        assert!((e - (1.78 * (1.0 - 0.045 * 8f64.powf(0.68)) - 0.64)).abs() < 1e-12);
        assert!((0.80..0.82).contains(&e), "{e}");
        assert!((k1(8.0, 0.0) - 1.0 / (PI * 8.0 * e)).abs() < 1e-15);
    }

    #[test]
    fn oswald_floor_hand_calculated() {
        // Hand calculation, A = 10, LE sweep 35 deg: A^0.68 = 4.786, x = 1 - 0.045*4.786 = 0.7846,
        // cos35^0.15 = 0.9705, e = 4.61*0.7846*0.9705 - 3.1 = 0.410 (Eq. 12.49). Raymer p. 444 says
        // typical e is 0.7 to 0.85, so the floor applies.
        let raw = oswald_efficiency_raw(10.0, 35.0);
        assert!((raw - 0.41).abs() < 0.005, "{raw}");
        assert_eq!(oswald_efficiency(10.0, 35.0), OSWALD_E_FLOOR);
        assert!(oswald_note(10.0, 35.0).is_some());
        // Inside the range nothing changes and no warning is given.
        assert!(oswald_note(8.0, 0.0).is_none());
        // Induced drag factor at the floor: 1/(pi*10*0.7) = 0.04547.
        assert!((k1(10.0, 35.0) - 0.045473).abs() < 1e-5);
        // Sailplane aspect ratio: raw is far below the band, floor + warning.
        assert!(oswald_efficiency_raw(20.0, 0.0) < 0.55);
        assert_eq!(oswald_efficiency(20.0, 0.0), OSWALD_E_FLOOR);
    }

    #[test]
    fn small_airplane_buildup_is_plausible() {
        let b = DragBuildup {
            components: vec![
                DragComponent {
                    name: "wing".into(),
                    shape: Shape::Lifting {
                        tc: 0.12,
                        xc_max: 0.3,
                        sweep_max_t_deg: 0.0,
                    },
                    s_wet: 2.0 * 16.0 * 1.02,
                    length: 1.4,
                    q: 1.0,
                    laminar: 0.0,
                },
                DragComponent {
                    name: "fuselage".into(),
                    shape: Shape::Fuselage {
                        fineness: 6.0,
                        legacy_form_factor: false,
                    },
                    s_wet: 22.0,
                    length: 7.5,
                    q: 1.0,
                    laminar: 0.0,
                },
                DragComponent {
                    name: "tail".into(),
                    shape: Shape::Lifting {
                        tc: 0.09,
                        xc_max: 0.3,
                        sweep_max_t_deg: 0.0,
                    },
                    s_wet: 7.0,
                    length: 1.0,
                    q: 1.04,
                    laminar: 0.0,
                },
            ],
            misc_d_over_q: 0.1,
            leakage_fraction: 0.05,
            roughness: Some(Roughness::SMOOTH_PAINT),
        };
        let d = b.parasite(16.0, 0.2, 1500.0, 0.0);
        assert!(d.cd0 > 0.018 && d.cd0 < 0.040, "cd0 {}", d.cd0);
        assert!(
            (d.cd0 - (d.components.iter().map(|c| c.cd0).sum::<f64>() + d.misc + d.leakage)).abs()
                < 1e-12
        );
    }

    #[test]
    fn wave_drag_rises_above_critical_mach() {
        assert_eq!(wave_drag(0.6, 0.87, 0.10, 30.0, 0.4), 0.0);
        assert!(wave_drag(0.95, 0.87, 0.10, 30.0, 0.4) > 0.0);
        assert!(wave_drag(1.05, 0.87, 0.10, 30.0, 0.4) > wave_drag(0.95, 0.87, 0.10, 30.0, 0.4));
        // Held above the model limit instead of growing as (M - Mcrit)^4 (0.17 at M 1.2 for H14).
        let at_limit = wave_drag(WAVE_MODEL_MAX_MACH, 0.87, 0.05, 40.0, 0.4);
        assert_eq!(wave_drag(2.0, 0.87, 0.05, 40.0, 0.4), at_limit);
        assert!(at_limit < 0.1);
    }

    #[test]
    fn wetted_area_branches_are_continuous_enough() {
        let a = wing_wetted_area(10.0, 0.06, 0.4, 1.0);
        let b = wing_wetted_area(10.0, 0.04, 0.4, 1.0);
        assert!((a - b).abs() / a < 0.02);
    }
}
