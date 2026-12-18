//! Supersonic first look: wave drag from a Sears-Haack equivalent-body estimate, an area-rule
//! check of the cross-section distribution, a drag-rise table against Mach and a supersonic
//! parasite-drag (CD0) buildup summary.
//!
//! Report-only, like [`crate::balance`]: it never changes the sizing. The reference area is the
//! sized wing area unless `ref_area` is given.
//!
//! Method (Raymer, Aircraft Design 6th ed., Ch. 12, Secs. 12.5.9 and 12.5.10, equations checked
//! against the rendered pages 432 to 439; the printed numbers in the 6th edition are 12.41 to
//! 12.45)
//! * Sears-Haack body (Eq. 12.42, 12.43): `r/r_max = [1 - (x/(l/2))^2]^0.75` for
//!   `-l/2 <= x <= l/2`, so the area is `A(x) = A_max [1 - (2x/l)^2]^1.5` and the volume is
//!   `3 pi A_max l / 16`.
//! * Its wave drag (Eq. 12.44): `(D/q)_SH = (9 pi / 2) (A_max / l)^2`. Raymer: `A_max` is the
//!   largest cross-section of the aircraft volume distribution with the inlet capture area
//!   subtracted; `l` is the aircraft length minus any portion of constant cross-section; if the
//!   maximum lies far behind the midpoint, `l` is twice the distance from the nose to the
//!   maximum. "Far behind" is not quantified in the book: `FAR_BEHIND` below is a PLACEHOLDER.
//! * Aircraft wave drag (Eq. 12.45):
//!   `(D/q)_wave = E_WD [1 - 0.386 (M - 1.2)^0.57 (1 - pi Lambda_LE^0.77 / 100)] (D/q)_SH` with
//!   `Lambda_LE` the leading-edge sweep in degrees. At and below Mach 1.2 the bracket is 1.
//!   Raymer notes the 0.386 seems optimistic and that 0.2 gives better results, so the
//!   coefficient is an input. `E_WD` is 1.0 for a perfect Sears-Haack body, 1.2 for a very clean
//!   blended delta, 1.8 to 2.2 for a typical supersonic fighter, bomber or SST, 2.5 to 3.0 for a
//!   bumpy distribution (F-15 about 2.9) and about 4.0 approximates a transport's drag rise.
//! * Supersonic CD0 (Eq. 12.41): `sum(Cf Swet)/Sref + CD_misc + CD_L&P + CD_wave`, with the form
//!   and interference factors set to 1 (those pressure drags are inside the wave drag).
//!   `CD_wave = (D/q)_wave / Sref`. The skin friction, miscellaneous and leak and protuberance
//!   terms are inputs (PLACEHOLDER in the example): use a subsonic buildup without the form
//!   factors.
//! * Transonic drag rise (Raymer Sec. 12.5.10, Fig. 12.32, rules of thumb): the drag at Mach 1.2
//!   (point A) is Eq. 12.45; at Mach 1.05 (B) it is equal to A; at Mach 1.0 (C) it is about half
//!   of B; the rise reaches 0.002 at the drag-divergence Mach `M_DD` (D, an input: Raymer Eq.
//!   12.46 with Figs. 12.29 and 12.30, not digitised here); the start of the rise `M_cr` is
//!   about 0.08 below `M_DD` (E). The book says to draw a straight line through B and C and fair
//!   a smooth curve from `M_cr` through `M_DD` into it. This module uses a straight line from
//!   Mach 1.0 to 1.05, a flat segment from 1.05 to 1.2, a quadratic from `M_DD` to point C and
//!   a cubic from `M_cr` to `M_DD`; the shape of those two fairings is a simplification
//!   (PLACEHOLDER), only the anchor points are Raymer's.
//! * Area-rule check: the cross-section distribution (a table of station and area, the
//!   Mach-1 normal cuts including wing, tails, nacelles and fuselage) is compared with a
//!   Sears-Haack body of the same length and volume (Raymer Sec. 12.5.9, Sec. 8.2 area rule (Figs. 8.4 and 8.5)):
//!   the RMS and largest area deviation, the count of local maxima ("bumps"), where the maximum
//!   sits and how much larger `A_max` is than the ideal body's. At Mach above 1 the real
//!   distribution depends on the Mach-plane cuts (Raymer Fig. 12.28, the Harris wave drag code);
//!   a single normal-cut table is the Mach 1 view only.
//!
//! Limitations: no Mach-plane (oblique cut) volume distributions, no wave drag due to lift, no
//! nonlinear transonic analysis (Raymer: the linear theory is wrong in the transonic regime, so
//! the table there is the rule-of-thumb fairing), no base drag, no inlet spillage drag. Every
//! default noted PLACEHOLDER is an assumption to edit.

use crate::stability::{Check, Status};
use crate::units::{Length, Qty, AREA};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Raymer: if the maximum cross-section lies "far behind" the midpoint the length is twice the
/// nose-to-maximum distance. Fraction of the length from the nose beyond which this applies.
/// PLACEHOLDER: the book gives no number.
const FAR_BEHIND: f64 = 0.6;
/// Two neighbouring stations whose areas differ by less than this fraction of `A_max` count as a
/// constant cross-section portion. PLACEHOLDER.
const CONST_TOL: f64 = 0.005;
/// Local maxima must stand this fraction of `A_max` above the trough beside them to count as a
/// bump. PLACEHOLDER.
const BUMP_PROMINENCE: f64 = 0.02;
/// Drag rise at the drag-divergence Mach number, Raymer's Douglas-style definition used for the
/// fairing in Fig. 12.32 ("0.002 by definition").
const CD_RISE_AT_MDD: f64 = 0.002;
/// Raymer: `M_cr` is roughly 0.08 below `M_DD`.
const MDD_MINUS_MCR: f64 = 0.08;

/// One point of the cross-section distribution.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// Station from the nose (any datum, increasing aft).
    pub station: Length,
    /// Total cross-sectional area at that station (Mach 1 normal cut), wing and body together.
    pub area: Qty<AREA>,
    /// Part of `area` that is wing, tails and nacelles and stays fixed in the area-rule
    /// optimization. Default 0.
    #[serde(default)]
    pub wing: Qty<AREA>,
    /// Smallest body area (total less wing) the optimization may leave at this station (cockpit,
    /// inlet duct, engine, fuel). Default 0.
    #[serde(default)]
    pub min_body: Qty<AREA>,
}

/// `[supersonic.optimize]`: area-rule optimization of the body area distribution.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct OptimizeInputs {
    /// Fourier terms of the area distribution (4 to 24).
    pub terms: usize,
}

impl Default for OptimizeInputs {
    fn default() -> Self {
        OptimizeInputs {
            terms: crate::wavedrag::DEFAULT_TERMS,
        }
    }
}

/// Result of the area-rule optimization (von Karman slender-body wave drag at Mach 1).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct OptimizationReport {
    pub terms: usize,
    /// RMS error of the Fourier fit to the table, fraction of the maximum area.
    pub fit_residual: f64,
    /// Wave drag `D/q` of the fitted table and of the optimized body, m2.
    pub dq_baseline: f64,
    pub dq_optimized: f64,
    /// Sears-Haack `D/q` of the same length and total volume (the lower bound), m2.
    pub dq_ideal: f64,
    /// Drag reduction, fraction.
    pub reduction: f64,
    /// `E_WD` equivalents relative to Eq. 12.44 for each body's own `A_max` less inlets.
    pub ewd_baseline: f64,
    pub ewd_optimized: f64,
    pub rows: Vec<OptimizedStation>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct OptimizedStation {
    pub station: f64,
    pub wing: f64,
    pub body: f64,
    pub body_optimized: f64,
    pub total_optimized: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct SupersonicInputs {
    /// Area-rule optimization of the body distribution; absent: not run.
    pub optimize: Option<OptimizeInputs>,
    /// Add the Mach-dependent wave drag (the table below) to the drag of every cruise, turn,
    /// climb and specific-excess-power constraint, at that constraint's Mach, with the wing area
    /// iterated to the sized design. Default off (report only).
    pub feed_constraints: bool,
    /// With `feed_constraints`: use the optimized body's `E_WD` instead of the table's `ewd`.
    pub feed_optimized: bool,
    /// Cross-section distribution, nose to tail, at least 5 stations.
    pub section: Vec<Section>,
    /// Inlet capture area, subtracted from the maximum area (Raymer Sec. 12.5.9).
    pub inlet_capture_area: Qty<AREA>,
    /// Leading-edge sweep of the wing (deg), for Eq. 12.45. Required.
    pub sweep_le_deg: Option<f64>,
    /// Wave-drag efficiency factor `E_WD`, 1.0 for a Sears-Haack body. PLACEHOLDER 2.0
    /// (typical supersonic fighter 1.8 to 2.2).
    pub ewd: f64,
    /// The 0.386 coefficient of Eq. 12.45. Raymer suggests 0.2 gives better results.
    pub decay_coeff: f64,
    /// Drag-divergence Mach number (Raymer Eq. 12.46, Figs. 12.29 and 12.30). PLACEHOLDER 0.9.
    pub mach_dd: f64,
    /// Supersonic skin friction `sum(Cf Swet)/Sref` without form or interference factors.
    pub cd_friction: f64,
    /// Miscellaneous drag (Eq. 12.41).
    pub cd_misc: f64,
    /// Leaks and protuberances drag (Eq. 12.41); Raymer: about the subsonic percentages.
    pub cd_leaks_protuberances: f64,
    /// Reference area override; default the sized wing area.
    pub ref_area: Option<Qty<AREA>>,
    /// Mach numbers of the drag table; empty: a default sweep from 0.8 to 2.2.
    pub mach: Vec<f64>,
}

impl Default for SupersonicInputs {
    fn default() -> Self {
        SupersonicInputs {
            optimize: None,
            feed_constraints: false,
            feed_optimized: false,
            section: vec![],
            inlet_capture_area: Qty(0.0),
            sweep_le_deg: None,
            ewd: 2.0,
            decay_coeff: 0.386,
            mach_dd: 0.9,
            cd_friction: 0.0,
            cd_misc: 0.0,
            cd_leaks_protuberances: 0.0,
            ref_area: None,
            mach: vec![],
        }
    }
}

const DEFAULT_MACH: [f64; 10] = [0.8, 0.9, 1.0, 1.05, 1.2, 1.4, 1.6, 1.8, 2.0, 2.2];

impl SupersonicInputs {
    pub fn check(&self) -> Result<(), String> {
        let bad = |m: &str| Err(format!("[supersonic] {m}"));
        if self.section.len() < 5 {
            return bad("needs at least 5 [[supersonic.section]] stations");
        }
        for s in &self.section {
            if !(s.station.0.is_finite() && s.area.0.is_finite() && s.area.0 >= 0.0) {
                return bad("section stations and areas must be finite and the area not negative");
            }
        }
        if self
            .section
            .windows(2)
            .any(|w| w[1].station.0 <= w[0].station.0)
        {
            return bad("section stations must increase from nose to tail");
        }
        for s in &self.section {
            let (w, m) = (s.wing.0, s.min_body.0);
            if !(w.is_finite() && m.is_finite() && w >= 0.0 && m >= 0.0 && w + m <= s.area.0 + 1e-9)
            {
                return bad("section wing and min_body must not be negative and must fit within the section area");
            }
        }
        if self.feed_optimized && !(self.feed_constraints && self.optimize.is_some()) {
            return bad("feed_optimized needs feed_constraints and [supersonic.optimize]");
        }
        if let Some(o) = &self.optimize {
            if !(4..=24).contains(&o.terms) {
                return bad("optimize.terms must be 4 to 24");
            }
        }
        if self.section.iter().all(|s| s.area.0 <= 0.0) {
            return bad("section areas must not all be zero");
        }
        if !(self.inlet_capture_area.0.is_finite() && self.inlet_capture_area.0 >= 0.0) {
            return bad("inlet_capture_area must not be negative");
        }
        let amax = self.section.iter().map(|s| s.area.0).fold(0.0, f64::max);
        if self.inlet_capture_area.0 >= amax {
            return bad("inlet_capture_area must be smaller than the largest section area");
        }
        match self.sweep_le_deg {
            Some(l) if (0.0..90.0).contains(&l) => {}
            _ => return bad("sweep_le_deg is required and must be in [0, 90)"),
        }
        if !(self.ewd.is_finite() && self.ewd >= 1.0 && self.ewd <= 6.0) {
            return bad("ewd must be in [1, 6] (1.0 is a perfect Sears-Haack body)");
        }
        if !(self.decay_coeff.is_finite() && (0.0..=1.0).contains(&self.decay_coeff)) {
            return bad("decay_coeff must be in [0, 1]");
        }
        if !(self.mach_dd > 0.5 && self.mach_dd < 1.0) {
            return bad("mach_dd must be in (0.5, 1.0)");
        }
        for (n, v) in [
            ("cd_friction", self.cd_friction),
            ("cd_misc", self.cd_misc),
            ("cd_leaks_protuberances", self.cd_leaks_protuberances),
        ] {
            if !(v.is_finite() && v >= 0.0) {
                return bad(&format!("{n} must not be negative"));
            }
        }
        if self
            .ref_area
            .is_some_and(|a| !(a.0.is_finite() && a.0 > 0.0))
        {
            return bad("ref_area must be positive");
        }
        if self
            .mach
            .iter()
            .any(|m| !(m.is_finite() && *m > 0.0 && *m <= 5.0))
        {
            return bad("mach values must be in (0, 5]");
        }
        Ok(())
    }
}

/// One row of the Mach table.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct MachPoint {
    pub mach: f64,
    pub regime: String,
    /// Wave (compressibility) drag coefficient on the reference area.
    pub cd_wave: f64,
    /// `sum(Cf Swet)/Sref + CD_misc + CD_L&P + CD_wave`.
    pub cd0: f64,
    /// Wave drag of an ideal Sears-Haack body of the same length and volume (`E_WD` = 1, same
    /// sweep correction), on the reference area.
    pub cd_wave_ideal: f64,
}

/// One station of the area-rule comparison.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AreaStation {
    pub station: f64,
    pub area: f64,
    /// Area of the Sears-Haack body of the same length and volume.
    pub ideal_area: f64,
    /// `(area - ideal) / ideal maximum area`.
    pub deviation: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SupersonicReport {
    pub ref_area: f64,
    pub length: f64,
    /// Length used in Eq. 12.44 (constant portions removed, or twice the nose-to-maximum
    /// distance), m.
    pub effective_length: f64,
    pub length_rule: String,
    pub a_max: f64,
    /// `a_max` less the inlet capture area.
    pub a_max_net: f64,
    pub x_max: f64,
    /// Station of the maximum as a fraction of the length from the nose.
    pub x_max_fraction: f64,
    pub volume: f64,
    /// Fineness `l / sqrt(4 A_max / pi)`.
    pub fineness: f64,
    pub constant_length: f64,
    /// Sears-Haack body of the same length and volume.
    pub ideal_a_max: f64,
    pub ideal_volume_coefficient: f64,
    pub rms_deviation: f64,
    pub max_deviation: f64,
    pub max_deviation_station: f64,
    pub bumps: usize,
    /// Eq. 12.44, m2.
    pub dq_sears_haack: f64,
    /// Eq. 12.45 at Mach 1.2 (bracket 1), m2.
    pub dq_wave_mach12: f64,
    pub ewd: f64,
    pub stations: Vec<AreaStation>,
    /// Present when `[supersonic.optimize]` is given.
    pub optimization: Option<OptimizationReport>,
    pub mach_table: Vec<MachPoint>,
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
}

impl SupersonicReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let mut v = vec![
            ("Reference area".into(), format!("{:.2} m2", self.ref_area)),
            (
                "Length, effective length".into(),
                format!(
                    "{:.2} m, {:.2} m ({})",
                    self.length, self.effective_length, self.length_rule
                ),
            ),
            (
                "Maximum cross-section".into(),
                format!(
                    "{:.3} m2 ({:.3} m2 less inlets) at {:.0} % of the length",
                    self.a_max,
                    self.a_max_net,
                    100.0 * self.x_max_fraction
                ),
            ),
            (
                "Volume, fineness".into(),
                format!("{:.2} m3, {:.1}", self.volume, self.fineness),
            ),
            (
                "Sears-Haack body, same length and volume".into(),
                format!("A_max {:.3} m2", self.ideal_a_max),
            ),
            (
                "Area-rule deviation".into(),
                format!(
                    "RMS {:.1} %, largest {:.1} % at station {:.2} m, {} bump(s)",
                    100.0 * self.rms_deviation,
                    100.0 * self.max_deviation,
                    self.max_deviation_station,
                    self.bumps
                ),
            ),
            (
                "(D/q) Sears-Haack, Eq. 12.44".into(),
                format!("{:.4} m2", self.dq_sears_haack),
            ),
            (
                "(D/q) wave at Mach 1.2, Eq. 12.45".into(),
                format!("{:.4} m2 (E_WD {:.2})", self.dq_wave_mach12, self.ewd),
            ),
        ];
        if let Some(o) = &self.optimization {
            v.push((
                "Area-rule optimization (von Karman, Mach 1)".into(),
                format!(
                    "(D/q) {:.4} to {:.4} m2 ({:.0} % lower), same-volume Sears-Haack {:.4} m2; E_WD {:.2} to {:.2}",
                    o.dq_baseline,
                    o.dq_optimized,
                    100.0 * o.reduction,
                    o.dq_ideal,
                    o.ewd_baseline,
                    o.ewd_optimized
                ),
            ));
        }
        for m in &self.mach_table {
            v.push((
                format!("Mach {:.2}", m.mach),
                format!("CD wave {:.4}, CD0 {:.4} ({})", m.cd_wave, m.cd0, m.regime),
            ));
        }
        v
    }
}

/// What `analyse` needs from the sized design.
pub struct SupersonicContext {
    /// Sized wing area, m2.
    pub wing_area: f64,
}

fn chk(name: &str, v: f64, lo: Option<f64>, hi: Option<f64>, status: Status, note: &str) -> Check {
    Check {
        name: name.into(),
        value: v,
        lo,
        hi,
        status,
        note: note.into(),
    }
}

fn band_status(v: f64, lo: Option<f64>, hi: Option<f64>) -> Status {
    if lo.is_some_and(|l| v < l) || hi.is_some_and(|h| v > h) {
        Status::Warn
    } else {
        Status::Ok
    }
}

/// Sears-Haack area at station `x` measured from the body midpoint, Eqs. 12.42 and 12.43 squared.
fn sh_area(a_max: f64, l: f64, x: f64) -> f64 {
    let t = 2.0 * x / l;
    if t.abs() >= 1.0 {
        0.0
    } else {
        a_max * (1.0 - t * t).powf(1.5)
    }
}

/// Eq. 12.44, `(D/q)` of a Sears-Haack body.
pub fn sears_haack_dq(a_max: f64, l: f64) -> f64 {
    4.5 * PI * (a_max / l).powi(2)
}

/// The Mach-dependent bracket of Eq. 12.45 (1 up to Mach 1.2).
pub fn wave_mach_factor(mach: f64, sweep_le_deg: f64, coeff: f64) -> f64 {
    if mach <= 1.2 {
        return 1.0;
    }
    let s = 1.0 - PI * sweep_le_deg.powf(0.77) / 100.0;
    (1.0 - coeff * (mach - 1.2).powf(0.57) * s).max(0.0)
}

/// Wave drag coefficient increment against Mach, Raymer Fig. 12.32 anchors. `cd_a` is Eq. 12.45
/// at Mach 1.2 divided by the reference area; above Mach 1.2 `factor(M)` scales it.
fn drag_rise(mach: f64, cd_a: f64, mdd: f64, factor: impl Fn(f64) -> f64) -> f64 {
    let mcr = mdd - MDD_MINUS_MCR;
    let cd_b = cd_a; // Mach 1.05
    let cd_c = (0.5 * cd_b).max(CD_RISE_AT_MDD); // Mach 1.0, not below the rise at M_DD
    if mach >= 1.2 {
        cd_a * factor(mach)
    } else if mach >= 1.05 {
        cd_b
    } else if mach >= 1.0 {
        cd_c + (cd_b - cd_c) * (mach - 1.0) / 0.05
    } else if mach >= mdd {
        let t = (mach - mdd) / (1.0 - mdd);
        CD_RISE_AT_MDD + (cd_c - CD_RISE_AT_MDD) * t * t
    } else if mach > mcr {
        CD_RISE_AT_MDD * ((mach - mcr) / (mdd - mcr)).powi(3)
    } else {
        0.0
    }
}

fn regime(m: f64, mdd: f64) -> &'static str {
    if m < mdd - MDD_MINUS_MCR {
        "subsonic, no rise"
    } else if m < 1.0 {
        "subsonic drag rise"
    } else if m < 1.2 {
        "transonic"
    } else {
        "supersonic"
    }
}

/// Trapezoid integral of `f` over the stations.
fn integrate(x: &[f64], f: &[f64]) -> f64 {
    x.windows(2)
        .zip(f.windows(2))
        .map(|(xs, fs)| 0.5 * (fs[0] + fs[1]) * (xs[1] - xs[0]))
        .sum()
}

pub fn analyse(
    inp: &SupersonicInputs,
    ctx: &SupersonicContext,
) -> Result<SupersonicReport, String> {
    inp.check()?;
    let sref = inp.ref_area.map(|a| a.0).unwrap_or(ctx.wing_area);
    if !(sref.is_finite() && sref > 0.0) {
        return Err("[supersonic] needs a positive reference (wing) area".into());
    }
    let sweep = inp.sweep_le_deg.unwrap_or(0.0);
    let x: Vec<f64> = inp.section.iter().map(|s| s.station.0).collect();
    let a: Vec<f64> = inp.section.iter().map(|s| s.area.0).collect();
    let x0 = x[0];
    let len = x[x.len() - 1] - x0;
    let a_max = a.iter().cloned().fold(0.0, f64::max);
    let a_net = a_max - inp.inlet_capture_area.0;
    let mut notes = vec![];

    // Station of the maximum: middle of a plateau at the maximum.
    let at_max: Vec<usize> = (0..a.len())
        .filter(|&i| a[i] >= a_max * (1.0 - CONST_TOL))
        .collect();
    let x_max = 0.5 * (x[at_max[0]] + x[*at_max.last().unwrap_or(&0)]);
    let x_frac = (x_max - x0) / len;

    // Constant cross-section portions are removed from the length (Raymer Sec. 12.5.9).
    let const_len: f64 = (1..x.len())
        .filter(|&i| (a[i] - a[i - 1]).abs() <= CONST_TOL * a_max)
        .map(|i| x[i] - x[i - 1])
        .sum();
    let (l_eff, length_rule) = if x_frac > FAR_BEHIND {
        notes.push(format!(
            "Maximum cross-section at {:.0} % of the length, behind the {:.0} % limit assumed \
             for 'far behind the midpoint' (PLACEHOLDER): the effective length is twice the \
             nose-to-maximum distance, as Raymer prescribes. Expect extra base drag from the \
             wedge shape (not modelled).",
            100.0 * x_frac,
            100.0 * FAR_BEHIND
        ));
        (2.0 * (x_max - x0), "twice nose to maximum".to_string())
    } else if const_len > 0.0 {
        (
            len - const_len,
            format!("less {const_len:.2} m of constant area"),
        )
    } else {
        (len, "full length".to_string())
    };
    if l_eff <= 0.0 {
        return Err("[supersonic] effective length is not positive: check the sections".into());
    }
    if inp.inlet_capture_area.0 > 0.0 {
        notes.push(
            "Inlet capture area subtracted from the maximum area only (Raymer Sec. 12.5.9).".into(),
        );
    }

    let vol = integrate(&x, &a);
    // Same length and volume: V = 3 pi A_max l / 16.
    let ideal_a = 16.0 * vol / (3.0 * PI * len);
    let mid = x0 + 0.5 * len;
    let stations: Vec<AreaStation> = x
        .iter()
        .zip(&a)
        .map(|(&xi, &ai)| {
            let ideal = sh_area(ideal_a, len, xi - mid);
            AreaStation {
                station: xi,
                area: ai,
                ideal_area: ideal,
                deviation: (ai - ideal) / ideal_a,
            }
        })
        .collect();
    let dev_sq: Vec<f64> = stations.iter().map(|s| s.deviation * s.deviation).collect();
    let rms = (integrate(&x, &dev_sq) / len).sqrt();
    let (max_dev, max_dev_x) = stations
        .iter()
        .map(|s| (s.deviation.abs(), s.station))
        .fold((0.0, x0), |acc, v| if v.0 > acc.0 { v } else { acc });

    // Bumps: local maxima standing BUMP_PROMINENCE * A_max above the lower neighbouring trough.
    let bumps = {
        // Walk the profile tracking the running peak and the trough since it.
        let thr = BUMP_PROMINENCE * a_max;
        let mut rising = true;
        let mut peak = a[0];
        let mut trough = a[0];
        let mut count = 0usize;
        for &v in &a[1..] {
            if rising {
                if v >= peak {
                    peak = v;
                } else if peak - v >= thr {
                    count += 1;
                    rising = false;
                    trough = v;
                }
            } else if v <= trough {
                trough = v;
            } else if v - trough >= thr {
                rising = true;
                peak = v;
            }
        }
        if rising {
            count += 1; // the last rise ends in a maximum (blunt tail)
        }
        count
    };

    let optimization = match &inp.optimize {
        None => None,
        Some(o) => {
            let wing: Vec<f64> = inp.section.iter().map(|s| s.wing.0).collect();
            let minb: Vec<f64> = inp.section.iter().map(|s| s.min_body.0).collect();
            match crate::wavedrag::optimize_body(&x, &a, &wing, &minb, o.terms) {
                Ok(r) => {
                    let ideal = sears_haack_dq(ideal_a, len);
                    let amax_of = |c: &[f64]| {
                        (0..400)
                            .map(|i| crate::wavedrag::area_fourier(len, c, len * i as f64 / 399.0))
                            .fold(0.0, f64::max)
                    };
                    let a_base = amax_of(&r.baseline_coeffs) - inp.inlet_capture_area.0;
                    let a_opt = amax_of(&r.coeffs) - inp.inlet_capture_area.0;
                    if r.fit_residual > 0.05 {
                        notes.push(format!(
                            "The Fourier fit misses the table by {:.1} % RMS (sharp features or a blunt base): the baseline drag is the smoothed body's.",
                            100.0 * r.fit_residual
                        ));
                    }
                    let rows = x
                        .iter()
                        .zip(inp.section.iter())
                        .map(|(&xi, sec)| {
                            let tot = crate::wavedrag::area_fourier(len, &r.coeffs, xi - x0);
                            OptimizedStation {
                                station: xi,
                                wing: sec.wing.0,
                                body: sec.area.0 - sec.wing.0,
                                body_optimized: (tot - sec.wing.0).max(0.0),
                                total_optimized: tot,
                            }
                        })
                        .collect();
                    Some(OptimizationReport {
                        terms: o.terms,
                        fit_residual: r.fit_residual,
                        dq_baseline: r.dq_baseline,
                        dq_optimized: r.dq_optimized,
                        dq_ideal: ideal,
                        reduction: 1.0 - r.dq_optimized / r.dq_baseline,
                        ewd_baseline: r.dq_baseline / sears_haack_dq(a_base, len),
                        ewd_optimized: r.dq_optimized / sears_haack_dq(a_opt, len),
                        rows,
                    })
                }
                Err(e) => {
                    notes.push(format!("Area-rule optimization failed: {e}"));
                    None
                }
            }
        }
    };
    let dq_sh = sears_haack_dq(a_net, l_eff);
    let dq12 = inp.ewd * dq_sh;
    let cd_a = dq12 / sref;
    let dq_ideal = sears_haack_dq(ideal_a, len);
    let cd_ideal_a = dq_ideal / sref;
    let cd_fixed = inp.cd_friction + inp.cd_misc + inp.cd_leaks_protuberances;
    let factor = |m: f64| wave_mach_factor(m, sweep, inp.decay_coeff);
    let machs: Vec<f64> = if inp.mach.is_empty() {
        DEFAULT_MACH.to_vec()
    } else {
        let mut m = inp.mach.clone();
        m.sort_by(|p, q| p.total_cmp(q));
        m.dedup();
        m
    };
    let mach_table: Vec<MachPoint> = machs
        .iter()
        .map(|&m| {
            let cd_wave = drag_rise(m, cd_a, inp.mach_dd, factor);
            let cd_wave_ideal = drag_rise(m, cd_ideal_a, inp.mach_dd, factor);
            MachPoint {
                mach: m,
                regime: regime(m, inp.mach_dd).to_string(),
                cd_wave,
                cd0: cd_fixed + cd_wave,
                cd_wave_ideal,
            }
        })
        .collect();
    if cd_fixed == 0.0 {
        notes.push("cd_friction, cd_misc and cd_leaks_protuberances are all zero: the CD0 column is the wave drag only.".into());
    }
    notes.push(
        "Below Mach 1 the CD0 column keeps the supersonic friction term (no form or interference \
         factors); use the subsonic buildup there."
            .into(),
    );
    notes.push(
        "Linear wave-drag theory is not valid transonically: the Mach 0.8 to 1.2 values follow \
         Raymer's rule-of-thumb drag-rise sketch (Fig. 12.32) with simplified fairings."
            .into(),
    );
    notes.push(
        "One normal-cut distribution is the Mach 1 view; at higher Mach the Mach-plane cuts differ \
         (Raymer Fig. 12.28)."
            .into(),
    );

    let fineness = len / (4.0 * a_max / PI).sqrt();
    let checks = vec![
        chk(
            "wave-drag efficiency E_WD",
            inp.ewd,
            Some(1.0),
            Some(2.2),
            if inp.ewd < 1.0 || inp.ewd > 3.0 {
                Status::Fail
            } else {
                band_status(inp.ewd, Some(1.0), Some(2.2))
            },
            "Raymer Sec. 12.5.9: 1.2 clean blended delta, 1.8 to 2.2 typical supersonic aircraft, 2.5 to 3.0 bumpy distribution (F-15 about 2.9)",
        ),
        chk(
            "maximum area position (fraction of length)",
            x_frac,
            Some(0.35),
            Some(FAR_BEHIND),
            band_status(x_frac, Some(0.35), Some(FAR_BEHIND)),
            "PLACEHOLDER band: Raymer only says a maximum far behind the midpoint doubles the nose-to-maximum length",
        ),
        chk(
            "area distribution maxima (bumps)",
            bumps as f64,
            None,
            Some(1.0),
            band_status(bumps as f64, None, Some(1.0)),
            "Raymer Sec. 12.5.9: the volume distribution should be smooth and bell-shaped; the wing puts a bump in it that coke-bottling reduces",
        ),
        chk(
            "RMS deviation from Sears-Haack (fraction of ideal A_max)",
            rms,
            None,
            Some(0.15),
            band_status(rms, None, Some(0.15)),
            "PLACEHOLDER threshold: a smoother match to the same-volume Sears-Haack body means lower wave drag at Mach 1 (Raymer Sec. 12.5.9)",
        ),
        chk(
            "maximum area relative to same-volume Sears-Haack",
            a_net / ideal_a,
            None,
            Some(1.3),
            band_status(a_net / ideal_a, None, Some(1.3)),
            "PLACEHOLDER threshold: lowering A_max helps more than smoothing, the term enters squared (Raymer Eq. 12.44)",
        ),
    ];

    Ok(SupersonicReport {
        ref_area: sref,
        length: len,
        effective_length: l_eff,
        length_rule,
        a_max,
        a_max_net: a_net,
        x_max,
        x_max_fraction: x_frac,
        volume: vol,
        fineness,
        constant_length: const_len,
        ideal_a_max: ideal_a,
        ideal_volume_coefficient: 3.0 * PI / 16.0,
        rms_deviation: rms,
        max_deviation: max_dev,
        max_deviation_station: max_dev_x,
        bumps,
        dq_sears_haack: dq_sh,
        dq_wave_mach12: dq12,
        ewd: inp.ewd,
        stations,
        optimization,
        mach_table,
        checks,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sears-Haack body of length 10 m and A_max 1 m2 sampled at 21 stations, plus a wing-like
    /// bump option.
    fn sh_inputs(bump: f64) -> SupersonicInputs {
        let n = 21;
        let section = (0..n)
            .map(|i| {
                let x = 10.0 * i as f64 / (n - 1) as f64;
                let mut area = sh_area(1.0, 10.0, x - 5.0);
                if (8..=12).contains(&i) {
                    area += bump;
                }
                Section {
                    station: Qty(x),
                    area: Qty(area),
                    wing: Qty(0.0),
                    min_body: Qty(0.0),
                }
            })
            .collect();
        SupersonicInputs {
            section,
            sweep_le_deg: Some(45.0),
            ewd: 1.0,
            ..Default::default()
        }
    }

    #[test]
    fn sears_haack_drag_matches_eq_12_44() {
        // (D/q) = 9 pi/2 (A_max/l)^2 = 4.5 pi 0.01
        assert!((sears_haack_dq(1.0, 10.0) - 4.5 * PI * 0.01).abs() < 1e-12);
    }

    #[test]
    fn ideal_body_has_volume_3pi_amax_l_over_16_and_no_deviation() {
        let r = analyse(&sh_inputs(0.0), &SupersonicContext { wing_area: 40.0 }).unwrap();
        let exact = 3.0 * PI * 1.0 * 10.0 / 16.0;
        // trapezoid on 21 stations: within 1 %
        assert!(
            (r.volume - exact).abs() / exact < 0.01,
            "{} vs {exact}",
            r.volume
        );
        assert!(r.rms_deviation < 0.02, "{}", r.rms_deviation);
        assert_eq!(r.bumps, 1);
        assert!((r.x_max_fraction - 0.5).abs() < 1e-9);
        assert!(
            r.checks.iter().all(|c| c.status == Status::Ok),
            "{:?}",
            r.checks
        );
    }

    #[test]
    fn bump_raises_deviation_and_is_flagged() {
        let ideal = analyse(&sh_inputs(0.0), &SupersonicContext { wing_area: 40.0 }).unwrap();
        let bumpy = analyse(&sh_inputs(0.4), &SupersonicContext { wing_area: 40.0 }).unwrap();
        assert!(bumpy.rms_deviation > ideal.rms_deviation + 0.05);
        assert!(bumpy.a_max > ideal.a_max);
    }

    #[test]
    fn mach_factor_and_anchor_points() {
        // Eq. 12.45 bracket at Mach 1.2 is 1; at Mach 2.0 and 45 deg sweep:
        // 1 - 0.386 * 0.8^0.57 * (1 - pi 45^0.77/100)
        let s = 1.0 - PI * 45f64.powf(0.77) / 100.0;
        let want = 1.0 - 0.386 * 0.8f64.powf(0.57) * s;
        assert!((wave_mach_factor(2.0, 45.0, 0.386) - want).abs() < 1e-12);
        assert_eq!(wave_mach_factor(1.2, 45.0, 0.386), 1.0);
        let mut inp = sh_inputs(0.0);
        inp.ewd = 2.0;
        inp.mach = vec![0.7, 0.9, 1.0, 1.05, 1.2];
        let r = analyse(&inp, &SupersonicContext { wing_area: 40.0 }).unwrap();
        let cd = |m: f64| r.mach_table.iter().find(|p| p.mach == m).unwrap().cd_wave;
        let a = r.dq_wave_mach12 / 40.0;
        // Raymer Fig. 12.32: B equals A, C is half of B, rise 0.002 at M_DD, none far below.
        assert!((cd(1.2) - a).abs() < 1e-12 && (cd(1.05) - a).abs() < 1e-12);
        assert!((cd(1.0) - 0.5 * a).abs() < 1e-12);
        assert!((cd(0.9) - 0.002).abs() < 1e-12);
        assert_eq!(cd(0.7), 0.0);
    }

    #[test]
    fn far_aft_maximum_doubles_nose_to_maximum_length() {
        let mut inp = sh_inputs(0.0);
        // Ramp up to the maximum at 80 % of the length.
        inp.section = (0..11)
            .map(|i| Section {
                station: Qty(i as f64),
                area: Qty(if i <= 8 {
                    i as f64 / 8.0
                } else {
                    1.0 - (i - 8) as f64 / 6.0
                }),
                ..Default::default()
            })
            .collect();
        let r = analyse(&inp, &SupersonicContext { wing_area: 40.0 }).unwrap();
        assert!((r.effective_length - 16.0).abs() < 1e-9);
    }

    #[test]
    fn constant_area_portion_is_removed_from_the_length() {
        let mut inp = sh_inputs(0.0);
        inp.section = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]
            .iter()
            .zip([0.0, 0.5, 1.0, 1.0, 1.0, 0.5, 0.0])
            .map(|(&x, a)| Section {
                station: Qty(x),
                area: Qty(a),
                ..Default::default()
            })
            .collect();
        let r = analyse(&inp, &SupersonicContext { wing_area: 40.0 }).unwrap();
        assert!(
            (r.effective_length - 4.0).abs() < 1e-9,
            "{}",
            r.effective_length
        );
    }

    #[test]
    fn rejects_bad_inputs() {
        let mut i = sh_inputs(0.0);
        i.sweep_le_deg = None;
        assert!(i.check().is_err());
        let mut i = sh_inputs(0.0);
        i.section.truncate(3);
        assert!(i.check().is_err());
        let mut i = sh_inputs(0.0);
        i.mach_dd = 1.1;
        assert!(i.check().is_err());
    }
}
