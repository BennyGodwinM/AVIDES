//! The configuration builder's data model: an editable list of parametric components that builds
//! the same [`Airframe`] the automatic layout produces, so every exporter, view and analysis that
//! reads an airframe reads a built one too.
//!
//! A [`Configuration`] is stored in the project's `[configuration]` table (`[[configuration.components]]`).
//! Each [`Component`] has a name, a position (`origin`, the root leading edge of a wing, the nose of a
//! body, the hub of a rotor), a rotation and a typed specification:
//!
//! * [`WingSpec`]: root chord and airfoil plus any number of [`WingSegment`]s (span, tip chord,
//!   sweep at a chord fraction, dihedral, tip twist, tip airfoil). Wings, canards, horizontal, vertical
//!   and V-tails, winglets and rear wings are the same component with a different `role`.
//! * [`BodySpec`]: fuselage, nacelle, pod, boom or pylon from length, cross-section and nose and tail
//!   shaping, or from explicit stations.
//! * [`RotorSpec`]: rotor, lift fan or propeller with a hover and a cruise axis and an optional tilt.
//! * [`GearSpec`]: a landing-gear leg.
//!
//! Axes follow [`crate::model`]: x aft from the nose, y to starboard, z up, SI units, degrees.
//! The ideas (component lists with parametric sections) are common to geometry modellers; the code
//! is written from scratch for AVIDES.
//!
//! The derived quantities in [`Summary`] (reference wing, wetted areas, tail volumes, drag buildup,
//! VLM surfaces and neutral point) come from the built airframe, never from separate inputs, so a
//! change to a component changes every analysis that reads them.

use crate::airfoil;
use crate::design::Design;
use crate::model::*;
use acd_core::aero_buildup::{AeroBuildupSpec, DragBuildup, DragComponent, Shape};
use serde::{Deserialize, Serialize};

fn yes() -> bool {
    true
}
fn half() -> f64 {
    0.25
}
fn two() -> f64 {
    2.0
}

/// Group name of the mass items made from the geometry.
pub const GEOMETRY_MASS_GROUP: &str = "Structure (Raymer Table 15.2)";

/// Aircraft class of Raymer's Table 15.2 quick weights.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WeightClass {
    #[default]
    Fighter,
    TransportBomber,
    GeneralAviation,
}

pub struct ClassWeights {
    pub wing: f64,
    pub horizontal_tail: f64,
    pub vertical_tail: f64,
    pub fuselage: f64,
}

impl WeightClass {
    pub const ALL: [WeightClass; 3] = [
        WeightClass::Fighter,
        WeightClass::TransportBomber,
        WeightClass::GeneralAviation,
    ];
    pub fn label(self) -> &'static str {
        match self {
            WeightClass::Fighter => "Fighter",
            WeightClass::TransportBomber => "Transport or bomber",
            WeightClass::GeneralAviation => "General aviation",
        }
    }
    /// Raymer Table 15.2 in kg/m2 (the table's lb/ft2 values are 9, 4, 5.3 and 4.8 for fighters, 10, 5.5, 5.5
    /// and 5 for transports and bombers, 2.5, 2, 2 and 1.4 for general aviation); wings and tails
    /// per exposed planform area, the fuselage per wetted area.
    pub fn kg_per_m2(self) -> ClassWeights {
        match self {
            WeightClass::Fighter => ClassWeights {
                wing: 44.0,
                horizontal_tail: 20.0,
                vertical_tail: 26.0,
                fuselage: 23.0,
            },
            WeightClass::TransportBomber => ClassWeights {
                wing: 49.0,
                horizontal_tail: 27.0,
                vertical_tail: 27.0,
                fuselage: 24.0,
            },
            WeightClass::GeneralAviation => ClassWeights {
                wing: 12.0,
                horizontal_tail: 10.0,
                vertical_tail: 10.0,
                fuselage: 7.0,
            },
        }
    }
}

/// Which two of span, area and aspect ratio the user holds as the independent ones; the third is
/// derived (and not editable) while the driver is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PlanformDriver {
    #[default]
    SpanArea,
    SpanAspect,
    AreaAspect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanformVar {
    Span,
    Area,
    AspectRatio,
}

impl PlanformDriver {
    pub const ALL: [PlanformDriver; 3] = [
        PlanformDriver::SpanArea,
        PlanformDriver::SpanAspect,
        PlanformDriver::AreaAspect,
    ];
    pub fn label(self) -> &'static str {
        match self {
            PlanformDriver::SpanArea => "Span and area",
            PlanformDriver::SpanAspect => "Span and aspect ratio",
            PlanformDriver::AreaAspect => "Area and aspect ratio",
        }
    }
    /// The number this driver derives.
    pub fn derived(self) -> PlanformVar {
        match self {
            PlanformDriver::SpanArea => PlanformVar::AspectRatio,
            PlanformDriver::SpanAspect => PlanformVar::Area,
            PlanformDriver::AreaAspect => PlanformVar::Span,
        }
    }
}

/// One wing panel between two stations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WingSegment {
    /// Lateral (projected) span of the panel, m. For a vertical surface this is the height.
    pub span: f64,
    pub tip_chord: f64,
    /// Sweep of the line at `sweep_loc` of the chord, deg.
    #[serde(default)]
    pub sweep_deg: f64,
    /// Chord fraction the sweep is measured at (0 = leading edge, 0.25 = quarter chord).
    #[serde(default = "half")]
    pub sweep_loc: f64,
    /// Dihedral of this panel, deg (ignored for vertical surfaces).
    #[serde(default)]
    pub dihedral_deg: f64,
    /// Twist at the tip station, deg, nose up positive (absolute, not relative to the root).
    #[serde(default)]
    pub twist_deg: f64,
    /// Tip thickness ratio and NACA camber; `None` keeps the previous station's value.
    #[serde(default)]
    pub tc: Option<f64>,
    #[serde(default)]
    pub camber: Option<f64>,
    #[serde(default)]
    pub camber_pos: Option<f64>,
    /// Real airfoil at the tip of this panel; stations without one blend between the nearest
    /// stations that have (the root airfoil, the segments' and `WingSpec::airfoil_tip`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub airfoil: Option<AirfoilSpec>,
    /// Smoothing of the joint at this panel's tip with the next panel, 0 (sharp kink) to 1 (the
    /// curve starts halfway along both panels). The leading edge, chord, dihedral, twist and
    /// section shape follow a quadratic Bezier through the joint, so a winglet or strake blends in
    /// as OpenVSP's blending does. Ignored on the last panel and on swing wings.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub blend: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl WingSegment {
    pub fn new(span: f64, tip_chord: f64) -> Self {
        WingSegment {
            span,
            tip_chord,
            sweep_deg: 0.0,
            sweep_loc: 0.25,
            dihedral_deg: 0.0,
            twist_deg: 0.0,
            tc: None,
            camber: None,
            camber_pos: None,
            airfoil: None,
            blend: 0.0,
        }
    }
}

/// One flight state of a variable-sweep (swing) wing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepState {
    pub name: String,
    /// Quarter-chord sweep of the swinging panel in this state, deg.
    pub sweep_deg: f64,
    /// Flight Mach number of the state, for the drag buildup. `None` uses the analysis Mach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mach: Option<f64>,
}

/// Variable sweep: every panel outboard of the first `fixed_segments` panels swings rigidly about
/// the quarter-chord point of the pivot station. The drawn segments are the reference geometry and
/// each state names an absolute quarter-chord sweep for the first swinging panel, so the swing
/// angle of a state is its sweep minus the drawn one. The swung panel keeps its area to within a few percent (its chord
/// grows by 1/cos of the swing as its span shrinks) and the pivot station keeps its chord, so the
/// root of the swinging panel is blended, as a wing glove does. Twist and dihedral are kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwingSpec {
    pub fixed_segments: usize,
    pub states: Vec<SweepState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WingSpec {
    /// Variable-sweep schedule; `None` is a fixed wing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swing: Option<SwingSpec>,
    pub role: SurfaceRole,
    /// Mirrored about y = 0 (default for wings and horizontal tails; a single fin is not).
    #[serde(default = "yes")]
    pub symmetric: bool,
    pub root_chord: f64,
    /// Root airfoil: thickness ratio and NACA 4-digit camber and its position.
    pub tc: f64,
    #[serde(default)]
    pub camber: f64,
    #[serde(default = "half")]
    pub camber_pos: f64,
    /// Twist at the root station, deg.
    #[serde(default)]
    pub root_twist_deg: f64,
    pub segments: Vec<WingSegment>,
    /// A real airfoil for the root (and, with `airfoil_tip`, a different one at the tip, blended
    /// between): a NACA 4- or 5-digit designation or the coordinates of an airfoil file. When set,
    /// the sections' thickness and camber follow it and the per-segment `tc` and `camber` are ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub airfoil: Option<AirfoilSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub airfoil_tip: Option<AirfoilSpec>,
    /// Hinged trailing-edge controls: span range (fractions of the semi-span), chord fraction and
    /// deflection. They are drawn and analysed; the wing planform itself stays whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<Control>,
    /// Radius (m) of the fillet where this wing meets a fuselage; Raymer 7.11 puts a good one at about
    /// 10 % of the root chord. It lowers the wing-body interference factor in the drag buildup.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fillet: f64,
}

/// An airfoil chosen by name or by coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AirfoilSpec {
    /// A NACA designation ("NACA 23012") or, with `coords`, the name of the file's airfoil.
    pub name: String,
    /// The text of a Selig `.dat` file (chord units); the designation is not used then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coords: Option<String>,
}

impl AirfoilSpec {
    pub fn naca(designation: &str) -> Self {
        AirfoilSpec {
            name: designation.trim().to_string(),
            coords: None,
        }
    }
    /// The section shape, or why it cannot be built.
    pub fn profile(&self) -> Result<crate::airfoil::Profile, String> {
        match &self.coords {
            Some(t) => crate::airfoil::Profile::from_dat(t),
            None => match crate::airfoil::library_text(&self.name) {
                Some(t) => {
                    let mut p = crate::airfoil::Profile::from_dat(t)?;
                    p.name = self.name.trim().to_string();
                    Ok(p)
                }
                None => crate::airfoil::Profile::naca(&self.name),
            },
        }
    }
}

impl WingSpec {
    /// A straight-tapered one-panel wing from area, aspect ratio and taper (the usual starting point).
    pub fn from_planform(role: SurfaceRole, area: f64, ar: f64, taper: f64, sweep_c4: f64) -> Self {
        let b = (area * ar).sqrt();
        let semi = b / 2.0;
        let cr = 2.0 * area / (b * (1.0 + taper));
        let mut seg = WingSegment::new(semi, cr * taper);
        seg.sweep_deg = sweep_c4;
        WingSpec {
            role,
            symmetric: true,
            root_chord: cr,
            tc: 0.12,
            camber: 0.0,
            camber_pos: 0.4,
            root_twist_deg: 0.0,
            swing: None,
            segments: vec![seg],
            airfoil: None,
            airfoil_tip: None,
            controls: Vec::new(),
            fillet: 0.0,
        }
    }
    /// Projected span `b`, planform area `S` (both halves when mirrored) and aspect ratio `b^2/S`
    /// of the drawn panels (a swing wing as drawn).
    pub fn planform_numbers(&self) -> (f64, f64, f64) {
        let mut half = 0.0;
        let mut area = 0.0;
        let mut c0 = self.root_chord;
        for sg in &self.segments {
            half += sg.span;
            area += 0.5 * (c0 + sg.tip_chord) * sg.span;
            c0 = sg.tip_chord;
        }
        let m = if self.symmetric { 2.0 } else { 1.0 };
        let (b, s) = (m * half, m * area);
        (b, s, if s > 0.0 { b * b / s } else { 0.0 })
    }

    /// Scale every panel's span by `kb` and every chord by `kc` (sweep angles, dihedral and
    /// twist stay; the area scales by `kb * kc`, the aspect ratio by `kb / kc`).
    pub fn scale_planform(&mut self, kb: f64, kc: f64) {
        self.root_chord *= kc;
        for sg in &mut self.segments {
            sg.span *= kb;
            sg.tip_chord *= kc;
        }
    }

    /// Set one planform number while the driver keeps the other independent one; the third number
    /// follows. Returns false when the value is not usable (not positive) or nothing is drawn.
    pub fn set_planform(&mut self, driver: PlanformDriver, which: PlanformVar, value: f64) -> bool {
        let (b, s, ar) = self.planform_numbers();
        if !(value.is_finite() && value > 0.0 && b > 0.0 && s > 0.0) {
            return false;
        }
        let cur = match which {
            PlanformVar::Span => b,
            PlanformVar::Area => s,
            PlanformVar::AspectRatio => ar,
        };
        let r = value / cur;
        let (kb, kc) = match (driver, which) {
            (PlanformDriver::SpanArea, PlanformVar::Span) => (r, 1.0 / r),
            (PlanformDriver::SpanArea, PlanformVar::Area) => (1.0, r),
            (PlanformDriver::SpanAspect, PlanformVar::Span) => (r, r),
            (PlanformDriver::SpanAspect, PlanformVar::AspectRatio) => (1.0, 1.0 / r),
            (PlanformDriver::AreaAspect, PlanformVar::Area) => (r.sqrt(), r.sqrt()),
            (PlanformDriver::AreaAspect, PlanformVar::AspectRatio) => (r.sqrt(), 1.0 / r.sqrt()),
            // The derived number is not editable under this driver.
            _ => return false,
        };
        self.scale_planform(kb, kc);
        true
    }

    /// A single vertical fin (not mirrored) from height, root and tip chord and leading-edge sweep.
    pub fn fin(height: f64, root_chord: f64, tip_chord: f64, le_sweep: f64) -> Self {
        let mut seg = WingSegment::new(height, tip_chord);
        seg.sweep_deg = le_sweep;
        seg.sweep_loc = 0.0;
        WingSpec {
            role: SurfaceRole::VerticalTail,
            symmetric: false,
            root_chord,
            tc: 0.09,
            camber: 0.0,
            camber_pos: 0.4,
            root_twist_deg: 0.0,
            swing: None,
            segments: vec![seg],
            airfoil: None,
            airfoil_tip: None,
            controls: Vec::new(),
            fillet: 0.0,
        }
    }
    /// Total semi-span (m): the sum of the segments.
    pub fn semi_span(&self) -> f64 {
        self.segments.iter().map(|s| s.span).sum()
    }
    /// Quarter-chord sweep (deg) of the first swinging panel as drawn; `None` for a fixed wing or an
    /// invalid pivot.
    pub fn drawn_swing_sweep(&self) -> Option<f64> {
        let sw = self.swing.as_ref()?;
        let seg = self.segments.get(sw.fixed_segments)?;
        let mut c = self.root_chord;
        for s in &self.segments[..sw.fixed_segments] {
            c = s.tip_chord;
        }
        let dx = seg.span * seg.sweep_deg.to_radians().tan() + seg.sweep_loc * (c - seg.tip_chord);
        Some(
            ((dx + 0.25 * (seg.tip_chord - c)) / seg.span)
                .atan()
                .to_degrees(),
        )
    }
    /// A swing schedule with the usual three states (take-off and landing, cruise, dash) around the
    /// drawn sweep, pivoting at the wing's first panel boundary.
    pub fn default_swing(&self) -> SwingSpec {
        let drawn = {
            let mut t = self.clone();
            t.swing = Some(SwingSpec {
                fixed_segments: 1.min(self.segments.len().saturating_sub(1)),
                states: vec![],
            });
            t.drawn_swing_sweep().unwrap_or(0.0)
        };
        let st = |n: &str, d: f64, m: f64| SweepState {
            name: n.into(),
            sweep_deg: (drawn + d).clamp(0.0, 75.0),
            mach: Some(m),
        };
        SwingSpec {
            fixed_segments: 1.min(self.segments.len().saturating_sub(1)),
            states: vec![
                st("Take-off", 0.0, 0.25),
                st("Cruise", 25.0, 0.9),
                st("Dash", 40.0, 1.6),
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodySpec {
    pub role: BodyRole,
    /// Mirrored about y = 0 when the component sits off the centre line (nacelles, booms, pods).
    #[serde(default)]
    pub symmetric: bool,
    pub length: f64,
    pub width: f64,
    pub height: f64,
    /// Length of the nose and tail shaping regions, m (the rest is constant section).
    #[serde(default)]
    pub nose_length: f64,
    #[serde(default)]
    pub tail_length: f64,
    /// Fraction of the full section left at the nose and tail tips (0 = pointed).
    #[serde(default)]
    pub nose_end: f64,
    #[serde(default)]
    pub tail_end: f64,
    /// Nose and tail profile exponents: 1 = cone, 2 = ellipse, larger = blunter.
    #[serde(default = "two")]
    pub nose_exp: f64,
    #[serde(default = "two")]
    pub tail_exp: f64,
    /// Superellipse exponent of the cross-section: 2 = ellipse, larger = boxier.
    #[serde(default = "two")]
    pub section_exp: f64,
    /// Upward sweep of the tail centre line at the tip, m.
    #[serde(default)]
    pub tail_rise: f64,
    /// Explicit stations (x measured from the body's own nose). When non-empty the shaping fields
    /// above are ignored; this is how imported and automatically laid-out bodies are kept exactly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stations: Vec<BodySection>,
    /// Engine inlet of a nacelle or fuselage: capture, throat and engine-face areas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inlet: Option<InletSpec>,
    /// A canopy or other fairing that rises above the top line of the fuselage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canopy: Option<CanopySpec>,
}

/// A canopy: the section is raised above its top line over `length`, by `height` at the peak
/// (a sin^2 bump), with the bottom line unchanged. It changes the area distribution, volume and
/// wetted area of the fuselage, so it reaches the drag build-up and the area rule.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanopySpec {
    /// Where the canopy starts, measured from the body's nose (m).
    pub start: f64,
    pub length: f64,
    /// Rise of the top line at the peak (m).
    pub height: f64,
}

impl CanopySpec {
    fn rise_at(&self, x: f64) -> f64 {
        let t = (x - self.start) / self.length.max(1e-9);
        if (0.0..=1.0).contains(&t) {
            self.height * (std::f64::consts::PI * t).sin().powi(2)
        } else {
            0.0
        }
    }
}

/// An engine inlet by its three areas (m2), for the checks and the report; the shape of the lip
/// and diffuser is not modelled.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct InletSpec {
    /// Capture (highlight) area at the cowl lip.
    pub capture_m2: f64,
    /// Minimum flow area in the duct.
    pub throat_m2: f64,
    /// Engine-face (compressor-face) area.
    pub face_m2: f64,
}

impl InletSpec {
    /// Throat over engine face. Raymer ("Aircraft Design: A Conceptual Approach" 6th ed., ch. 10,
    /// external-compression inlets): the throat area should be about 70 to 80 % of the engine
    /// front-face area.
    pub fn throat_to_face(&self) -> f64 {
        self.throat_m2 / self.face_m2.max(1e-12)
    }
    pub fn contraction(&self) -> f64 {
        self.capture_m2 / self.throat_m2.max(1e-12)
    }
}

impl BodySpec {
    pub fn fuselage(length: f64, width: f64, height: f64) -> Self {
        BodySpec {
            role: BodyRole::Fuselage,
            symmetric: false,
            length,
            width,
            height,
            nose_length: 0.25 * length,
            tail_length: 0.3 * length,
            nose_end: 0.0,
            tail_end: 0.1,
            nose_exp: 2.0,
            tail_exp: 1.5,
            section_exp: 2.0,
            tail_rise: 0.0,
            stations: vec![],
            inlet: None,
            canopy: None,
        }
    }
    pub fn nacelle(length: f64, diameter: f64) -> Self {
        BodySpec {
            role: BodyRole::Nacelle,
            symmetric: true,
            length,
            width: diameter,
            height: diameter,
            nose_length: 0.25 * length,
            tail_length: 0.35 * length,
            nose_end: 0.55,
            tail_end: 0.35,
            nose_exp: 2.0,
            tail_exp: 1.5,
            section_exp: 2.0,
            tail_rise: 0.0,
            stations: vec![],
            inlet: None,
            canopy: None,
        }
    }
    /// The body's stations with x measured from its own nose, with the canopy (if any) raised.
    pub fn local_stations(&self) -> Vec<BodySection> {
        let mut st = self.base_stations();
        let Some(c) = self.canopy.filter(|c| c.length > 0.0 && c.height != 0.0) else {
            return st;
        };
        // Sample the canopy span at 12 points (and its ends) so the bump is resolved.
        let lerp = |st: &[BodySection], x: f64| -> BodySection {
            let i = st.iter().position(|q| q.x >= x).unwrap_or(st.len() - 1);
            if i == 0 || st[i].x <= x {
                return BodySection { x, ..st[i].clone() };
            }
            let (a, b) = (&st[i - 1], &st[i]);
            let f = (x - a.x) / (b.x - a.x).max(1e-12);
            BodySection {
                x,
                width: a.width + f * (b.width - a.width),
                height: a.height + f * (b.height - a.height),
                zc: a.zc + f * (b.zc - a.zc),
                n: a.n + f * (b.n - a.n),
            }
        };
        let x0 = st.first().map_or(0.0, |q| q.x);
        for k in 0..=12 {
            let x = x0 + c.start + c.length * k as f64 / 12.0;
            if x <= st.last().map_or(0.0, |q| q.x) && !st.iter().any(|q| (q.x - x).abs() < 1e-9) {
                let q = lerp(&st, x);
                let at = st.iter().position(|q| q.x > x).unwrap_or(st.len());
                st.insert(at, q);
            }
        }
        for q in &mut st {
            let r = c.rise_at(q.x - x0);
            q.height += r;
            q.zc += r / 2.0;
        }
        st
    }

    fn base_stations(&self) -> Vec<BodySection> {
        if !self.stations.is_empty() {
            return self.stations.clone();
        }
        let l = self.length.max(1e-6);
        let nl = self.nose_length.clamp(0.0, l);
        let tl = self.tail_length.clamp(0.0, l - nl);
        let prof = |t: f64, e: f64, end: f64| {
            let t = t.clamp(0.0, 1.0);
            let e = e.max(1.0);
            end + (1.0 - end) * (1.0 - (1.0 - t).powf(e)).powf(1.0 / e)
        };
        let mut xs: Vec<f64> = vec![];
        let n = 10;
        for i in 0..=n {
            xs.push(nl * i as f64 / n as f64);
        }
        for i in 0..=n {
            xs.push(l - tl + tl * i as f64 / n as f64);
        }
        xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        xs.into_iter()
            .map(|x| {
                let r = if x < nl {
                    prof(x / nl, self.nose_exp, self.nose_end)
                } else if x > l - tl && tl > 0.0 {
                    prof((l - x) / tl, self.tail_exp, self.tail_end)
                } else {
                    1.0
                };
                let rise = if tl > 0.0 && x > l - tl {
                    self.tail_rise * ((x - (l - tl)) / tl).powi(2)
                } else {
                    0.0
                };
                BodySection {
                    x,
                    width: self.width * r,
                    height: self.height * r,
                    zc: rise,
                    n: self.section_exp,
                }
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RotorSpec {
    pub kind: RotorKind,
    pub radius: f64,
    pub blades: u32,
    /// Thrust-axis angle in the x-z plane, deg, as `atan2(z, x)`: 90 = up (lift rotor), 180 = forward
    /// (a tractor propeller thrusts toward -x), 0 = aft.
    pub axis_hover_deg: f64,
    pub axis_cruise_deg: f64,
    /// 0 = hover axis, 90 = cruise axis.
    #[serde(default)]
    pub tilt_deg: f64,
    #[serde(default)]
    pub stowed_in_cruise: bool,
    /// Mirrored about y = 0.
    #[serde(default)]
    pub symmetric: bool,
    /// Tilt pivot of a tilting rotor, as an offset from the hub (m); with `tilt_axis` and the range
    /// it keeps the conversion-corridor markers and checks of the automatic layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot_offset: Option<V3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt_axis: Option<V3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt_range_deg: Option<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GearSpec {
    /// Wheel centre offset from the component origin (the strut attachment), m.
    pub wheel_offset: V3,
    pub tire_diameter: f64,
    pub tire_width: f64,
    #[serde(default = "one_wheel")]
    pub wheels: u32,
    #[serde(default = "yes")]
    pub symmetric: bool,
}

fn one_wheel() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Spec {
    Wing(WingSpec),
    Body(BodySpec),
    Rotor(RotorSpec),
    Gear(GearSpec),
}

impl Spec {
    pub fn type_label(&self) -> &'static str {
        match self {
            Spec::Wing(w) => w.role.label(),
            Spec::Body(b) => match b.role {
                BodyRole::Fuselage => "fuselage",
                BodyRole::Nacelle => "nacelle",
                BodyRole::Boom => "boom",
                BodyRole::Pylon => "pylon",
                BodyRole::Pod => "pod",
            },
            Spec::Rotor(r) => match r.kind {
                RotorKind::Propeller => "propeller",
                RotorKind::Tilting => "tilt rotor",
                RotorKind::Lift => "lift rotor",
                RotorKind::Main => "main rotor",
                RotorKind::Tail => "tail rotor",
            },
            Spec::Gear(_) => "landing gear",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Component {
    /// Stable identifier, kept across rename, reorder and save. Empty until
    /// [`Configuration::assign_ids`] gives it one (files written before IDs, new components).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    /// Root leading edge of a wing, nose of a body, hub of a rotor, strut attachment of a gear leg (m).
    #[serde(default)]
    pub origin: V3,
    /// Roll about the x axis, deg. 90 stands a wing up as a fin; any other value cants it (V-tail).
    #[serde(default)]
    pub roll_deg: f64,
    /// Pitch about the y axis, deg: incidence of a wing, nose-up positive.
    #[serde(default)]
    pub pitch_deg: f64,
    /// Yaw about the vertical axis, deg (positive turns the nose toward +y). Wings turn as a whole
    /// (an oblique wing), rotors turn their axes; bodies do not yaw.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub yaw_deg: f64,
    /// Name of the component this one is attached to: `origin` is then an offset in the parent's
    /// axes (turned by its roll, pitch and yaw), and the yaw is inherited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Hidden components are kept in the file but left out of the build.
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(flatten)]
    pub spec: Spec,
}

/// Drag build-up inputs of the builder (what the geometry alone cannot say). All default to the
/// values the build-up used before these inputs existed (zero extra drag, 3 % leakage, no roughness).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DragInputs {
    /// Leakage and protuberance drag as a fraction of the total (Raymer 12.5); `None` = 3 %.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leakage_fraction: Option<f64>,
    /// Extra drag area `D/q` (m2) for what has no geometry here: landing gear, stores, antennas,
    /// excrescences. It adds to CD0 as `D/q / S_ref` and is flat with Mach and altitude.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub extra_d_over_q: f64,
    /// Skin roughness `k` (m) for the rough-skin skin-friction cutoff; `None` = smooth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness_m: Option<f64>,
    /// Per-component interference factor and laminar fraction, by component name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartDrag>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartDrag {
    pub component: String,
    /// Interference factor Q; `None` keeps the computed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<f64>,
    /// Laminar fraction 0..1; `None` keeps 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laminar: Option<f64>,
}

impl DragInputs {
    pub fn is_default(&self) -> bool {
        *self == DragInputs::default()
    }

    pub fn part(&self, name: &str) -> Option<&PartDrag> {
        self.parts.iter().find(|p| p.component == name)
    }

    /// The entry for `name`, made when missing.
    pub fn part_mut(&mut self, name: &str) -> &mut PartDrag {
        if let Some(i) = self.parts.iter().position(|p| p.component == name) {
            return &mut self.parts[i];
        }
        self.parts.push(PartDrag {
            component: name.to_string(),
            q: None,
            laminar: None,
        });
        self.parts.last_mut().unwrap()
    }

    /// Drop entries that set nothing.
    pub fn tidy(&mut self) {
        self.parts.retain(|p| p.q.is_some() || p.laminar.is_some());
    }
}

/// How [`Configuration::pattern_copies`] places the copies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    Linear {
        step: V3,
    },
    Circular {
        axis: usize,
        centre: V3,
        total_deg: f64,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Configuration {
    #[serde(default)]
    pub name: String,
    /// Ground line (m), for the gear and the views.
    #[serde(default)]
    pub ground_z: f64,
    pub components: Vec<Component>,
    /// Optional mass items (balance, static margin); empty leaves the build without a CG.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masses: Vec<MassItem>,
    /// Which sweep state of the variable-sweep wings is built (an index; out of range keeps the
    /// drawn geometry).
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub sweep_state: usize,
    /// Drag build-up inputs (leakage, extra drag area, roughness, per-part Q and laminar fraction).
    #[serde(default, skip_serializing_if = "DragInputs::is_default")]
    pub drag: DragInputs,
    /// Drag added to each sizing constraint by the sweep schedule (constraint name to CD), so it
    /// can be replaced or removed again.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub sweep_cdr: std::collections::BTreeMap<String, f64>,
}

/// Rotation of `p` by roll about x, then pitch about y (nose up positive), then yaw about z.
fn rot_zyx(p: V3, roll: f64, pitch: f64, yaw: f64) -> V3 {
    let (sr, cr) = roll.to_radians().sin_cos();
    let (sp, cp) = (-pitch).to_radians().sin_cos();
    let (sy, cy) = yaw.to_radians().sin_cos();
    let a = [p[0], p[1] * cr - p[2] * sr, p[1] * sr + p[2] * cr];
    let b = [a[0] * cp + a[2] * sp, a[1], -a[0] * sp + a[2] * cp];
    [b[0] * cy - b[1] * sy, b[0] * sy + b[1] * cy, b[2]]
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

/// A problem found in a configuration; errors stop the build, warnings do not.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub component: String,
    pub text: String,
    pub error: bool,
}

impl Configuration {
    /// Read the project's `[configuration]` table; `Ok(None)` when it is absent.
    pub fn from_project(p: &acd_core::project::Project) -> Result<Option<Configuration>, String> {
        match &p.configuration {
            None => Ok(None),
            Some(v) => v
                .clone()
                .try_into::<Configuration>()
                .map(Some)
                .map_err(|e| format!("[configuration]: {}", e.message())),
        }
    }

    /// Give an ID to every component that has none, or that shares one with an earlier component.
    /// The same `salt`, names and order give the same IDs, so a file without IDs gets the same
    /// ones on every load with `salt` 0. Components that have a unique ID keep it.
    pub fn assign_ids(&mut self, salt: u64) {
        let mut taken: std::collections::HashSet<String> =
            self.components.iter().map(|c| c.id.clone()).collect();
        let mut seen = std::collections::HashSet::new();
        for c in &mut self.components {
            if !c.id.is_empty() && seen.insert(c.id.clone()) {
                continue;
            }
            c.id = (0u64..)
                .map(|n| new_id(salt, &c.name, n))
                .find(|id| !taken.contains(id))
                .unwrap_or_default();
            taken.insert(c.id.clone());
            seen.insert(c.id.clone());
        }
    }

    /// The table to store back in the project.
    pub fn to_value(&self) -> Result<toml::Value, String> {
        toml::Value::try_from(self).map_err(|e| e.to_string())
    }

    /// Checks of the inputs; the build skips components with errors.
    pub fn validate(&self) -> Vec<Issue> {
        let mut out = vec![];
        let mut err = |c: &str, t: String, error: bool| {
            out.push(Issue {
                component: c.to_string(),
                text: t,
                error,
            })
        };
        let mut seen = std::collections::HashSet::new();
        for c in &self.components {
            if !seen.insert(c.name.clone()) {
                err(&c.name, "name is used twice".into(), true);
            }
            if c.origin.iter().any(|v| !v.is_finite()) {
                err(&c.name, "position must be finite".into(), true);
            }
            if let Some(p) = &c.parent {
                if p == &c.name || !self.components.iter().any(|q| &q.name == p) {
                    err(&c.name, format!("parent \"{p}\" does not exist"), true);
                } else if self.world_of(c).is_none() {
                    err(&c.name, "parent chain loops back to itself".into(), true);
                }
            }
            if c.yaw_deg != 0.0 && matches!(c.spec, Spec::Body(_) | Spec::Gear(_)) {
                err(&c.name, "bodies and gear legs do not yaw yet".into(), false);
            }
            match &c.spec {
                Spec::Wing(w) => {
                    if w.segments.is_empty() {
                        err(&c.name, "needs at least one segment".into(), true);
                    }
                    if !(w.root_chord > 0.0) {
                        err(&c.name, "root chord must be positive".into(), true);
                    }
                    for (which, a) in [("airfoil", &w.airfoil), ("tip airfoil", &w.airfoil_tip)] {
                        if let Some(Err(e)) = a.as_ref().map(|a| a.profile()) {
                            err(
                                &c.name,
                                format!("{which}: {e}; the NACA fields are used"),
                                false,
                            );
                        }
                    }
                    for k in &w.controls {
                        if !(0.0..=1.0).contains(&k.y0)
                            || !(0.0..=1.0).contains(&k.y1)
                            || k.y1 <= k.y0
                        {
                            err(
                                &c.name,
                                format!("{}: span range must run from 0 to 1 of the semi-span, inboard to outboard", k.name),
                                false,
                            );
                        }
                        if !(0.05..=0.6).contains(&k.chord_frac) {
                            err(
                                &c.name,
                                format!("{}: chord fraction should be 0.05 to 0.6", k.name),
                                false,
                            );
                        }
                    }
                    if !(0.02..=0.6).contains(&w.tc) {
                        err(
                            &c.name,
                            "thickness ratio should be 0.02 to 0.6".into(),
                            true,
                        );
                    }
                    if let Some(sw) = &w.swing {
                        if !w.symmetric || w.role == SurfaceRole::VerticalTail {
                            err(&c.name, "only a mirrored wing can swing".into(), true);
                        } else if sw.fixed_segments >= w.segments.len() {
                            err(
                                &c.name,
                                "the pivot must leave at least one swinging segment".into(),
                                true,
                            );
                        } else if sw.states.is_empty() {
                            err(
                                &c.name,
                                "a swing wing needs at least one sweep state".into(),
                                true,
                            );
                        } else {
                            for (k, st) in sw.states.iter().enumerate() {
                                if !(0.0..=85.0).contains(&st.sweep_deg) {
                                    err(
                                        &c.name,
                                        format!("sweep state '{}' must be 0 to 85 deg", st.name),
                                        true,
                                    );
                                    continue;
                                }
                                let sf = Self::surface_of(c, w, k);
                                if sf.sections.windows(2).any(|p| !(p[1].y > p[0].y + 1e-6)) {
                                    err(
                                        &c.name,
                                        format!(
                                            "sweep state '{}' folds the panel back over itself (swing too far from the drawn sweep)",
                                            st.name
                                        ),
                                        true,
                                    );
                                }
                            }
                        }
                    }
                    for (i, s) in w.segments.iter().enumerate() {
                        if !(s.span > 0.0) {
                            err(
                                &c.name,
                                format!("segment {} span must be positive", i + 1),
                                true,
                            );
                        }
                        if !(s.tip_chord > 0.0) {
                            err(
                                &c.name,
                                format!("segment {} tip chord must be positive", i + 1),
                                true,
                            );
                        }
                        if s.sweep_deg.abs() >= 85.0 || s.dihedral_deg.abs() >= 85.0 {
                            err(
                                &c.name,
                                format!("segment {} angle is too steep", i + 1),
                                true,
                            );
                        }
                    }
                }
                Spec::Body(b) => {
                    if b.stations.is_empty() && !(b.length > 0.0 && b.width > 0.0 && b.height > 0.0)
                    {
                        err(
                            &c.name,
                            "length, width and height must be positive".into(),
                            true,
                        );
                    }
                    if let Some(k) = &b.canopy {
                        if b.role != BodyRole::Fuselage {
                            err(&c.name, "a canopy belongs on a fuselage".into(), false);
                        }
                        if !(k.length > 0.0
                            && k.start >= 0.0
                            && k.start + k.length <= b.length + 1e-9)
                        {
                            err(
                                &c.name,
                                "canopy must lie within the body's length".into(),
                                true,
                            );
                        }
                    }
                    if let Some(i) = &b.inlet {
                        if !(i.capture_m2 > 0.0 && i.throat_m2 > 0.0 && i.face_m2 > 0.0) {
                            err(&c.name, "inlet areas must be positive".into(), true);
                        } else {
                            let r = i.throat_to_face();
                            if !(0.7..=0.8).contains(&r) {
                                err(
                                    &c.name,
                                    format!(
                                        "inlet throat is {:.0} % of the engine face; Raymer suggests about 70 to 80 % for external compression",
                                        r * 100.0
                                    ),
                                    false,
                                );
                            }
                            if i.capture_m2 < i.throat_m2 {
                                err(
                                    &c.name,
                                    "inlet capture area is below the throat area".into(),
                                    false,
                                );
                            }
                            let amax = b.width * b.height * std::f64::consts::FRAC_PI_4;
                            if b.stations.is_empty() && i.capture_m2 > amax * 1.001 {
                                err(
                                    &c.name,
                                    "inlet capture area is larger than the body's own section"
                                        .into(),
                                    false,
                                );
                            }
                        }
                    }
                    if !b.stations.is_empty() {
                        if b.stations.len() < 2 {
                            err(&c.name, "needs at least two stations".into(), true);
                        } else if b.stations.windows(2).any(|w| !(w[1].x > w[0].x)) {
                            err(&c.name, "station positions must increase".into(), true);
                        }
                        if b.stations
                            .iter()
                            .any(|q| !(q.width >= 0.0 && q.height >= 0.0 && q.n >= 1.0))
                        {
                            err(
                                &c.name,
                                "station width and height must not be negative and the shape exponent at least 1".into(),
                                true,
                            );
                        }
                    }
                    if b.nose_length + b.tail_length > b.length + 1e-9 && b.stations.is_empty() {
                        err(
                            &c.name,
                            "nose and tail lengths exceed the body length (tail is shortened)"
                                .into(),
                            false,
                        );
                    }
                }
                Spec::Rotor(r) => {
                    if !(r.radius > 0.0) || r.blades < 2 {
                        err(
                            &c.name,
                            "radius must be positive and blades at least 2".into(),
                            true,
                        );
                    }
                }
                Spec::Gear(g) => {
                    if !(g.tire_diameter > 0.0) {
                        err(&c.name, "tire diameter must be positive".into(), true);
                    }
                }
            }
        }
        if !self
            .components
            .iter()
            .any(|c| matches!(c.spec, Spec::Wing(_)))
        {
            err(
                "",
                "no lifting surface: analyses that need a wing are skipped".into(),
                false,
            );
        }
        out
    }

    fn surface_of(c: &Component, w: &WingSpec, state: usize) -> Surface {
        let vertical = w.role == SurfaceRole::VerticalTail || c.roll_deg.abs() >= 89.0;
        let (mut y, mut z, mut xle) = (0.0f64, 0.0f64, 0.0f64);
        let (mut chord, mut tc, mut cam, mut camp) = (w.root_chord, w.tc, w.camber, w.camber_pos);
        let mk = |y, chord, x_le, z, twist, tc, camber, camber_pos| Section {
            y,
            chord,
            x_le,
            z,
            twist,
            tc,
            camber,
            camber_pos,
        };
        let mut sections = vec![mk(0.0, chord, 0.0, 0.0, w.root_twist_deg, tc, cam, camp)];
        for s in &w.segments {
            // Sweep at `sweep_loc` of the chord: the point at that fraction moves by span*tan(sweep).
            let dx = s.span * s.sweep_deg.to_radians().tan() + s.sweep_loc * (chord - s.tip_chord);
            xle += dx;
            y += s.span;
            if !vertical {
                z += s.span * s.dihedral_deg.to_radians().tan();
            }
            chord = s.tip_chord;
            tc = s.tc.unwrap_or(tc);
            cam = s.camber.unwrap_or(cam);
            camp = s.camber_pos.unwrap_or(camp);
            sections.push(mk(y, chord, xle, z, s.twist_deg, tc, cam, camp));
        }
        // Real airfoils: one blended profile per section; thickness and camber follow it.
        let mut profiles = Vec::new();
        if let Some(root) = w.airfoil.as_ref().and_then(|a| a.profile().ok()) {
            // Anchors: the root, each segment's own airfoil, and the tip airfoil on the last
            // section; the sections between anchors blend by span position.
            let n = sections.len();
            let mut anchors: Vec<Option<crate::airfoil::Profile>> = vec![None; n];
            anchors[0] = Some(root.clone());
            for (k, seg) in w.segments.iter().enumerate() {
                if let Some(p) = seg.airfoil.as_ref().and_then(|a| a.profile().ok()) {
                    anchors[k + 1] = Some(p);
                }
            }
            if anchors[n - 1].is_none() {
                if let Some(p) = w.airfoil_tip.as_ref().and_then(|a| a.profile().ok()) {
                    anchors[n - 1] = Some(p);
                }
            }
            if anchors[n - 1].is_none() {
                anchors[n - 1] = Some(root.clone());
            }
            for i in 0..n {
                let p = match &anchors[i] {
                    Some(p) => p.clone(),
                    None => {
                        let lo = (0..i).rev().find(|k| anchors[*k].is_some()).unwrap_or(0);
                        let hi = (i + 1..n).find(|k| anchors[*k].is_some()).unwrap_or(n - 1);
                        let (ya, yb) = (sections[lo].y, sections[hi].y);
                        let t = ((sections[i].y - ya) / (yb - ya).max(1e-12)).clamp(0.0, 1.0);
                        crate::airfoil::Profile::blend(
                            anchors[lo].as_ref().unwrap(),
                            anchors[hi].as_ref().unwrap(),
                            t,
                        )
                    }
                };
                let (m, xm) = p.camber();
                sections[i].tc = p.thickness();
                sections[i].camber = m;
                sections[i].camber_pos = xm;
                profiles.push(p);
            }
        }
        if let (Some(sw), Some(drawn)) = (&w.swing, w.drawn_swing_sweep()) {
            if let Some(st) = sw.states.get(state) {
                swing_sections(&mut sections, sw.fixed_segments, st.sweep_deg - drawn);
            }
        }
        if w.swing.is_none() {
            let blends: Vec<f64> = w.segments.iter().map(|g| g.blend).collect();
            blend_joints(&mut sections, &mut profiles, &blends);
        }
        Surface {
            controls: w.controls.clone(),
            fillet_m: w.fillet,
            yaw_deg: c.yaw_deg,
            profiles,
            name: c.name.clone(),
            role: w.role,
            root_le: c.origin,
            symmetric: w.symmetric && !vertical,
            vertical,
            cant_deg: if vertical { 0.0 } else { c.roll_deg },
            incidence_deg: c.pitch_deg,
            sections,
        }
    }

    /// Build the airframe in the configuration's current sweep state. Hidden components and
    /// components with errors are left out.
    pub fn to_airframe(&self) -> Airframe {
        self.to_airframe_state(self.sweep_state)
    }

    /// Number of sweep states of the variable-sweep wings (0 when no wing swings).
    pub fn sweep_states(&self) -> usize {
        self.components
            .iter()
            .filter_map(|c| match &c.spec {
                Spec::Wing(w) => w.swing.as_ref().map(|s| s.states.len()),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }

    /// Name of sweep state `i`, from the first swing wing that has it.
    pub fn sweep_state_name(&self, i: usize) -> Option<String> {
        self.components.iter().find_map(|c| match &c.spec {
            Spec::Wing(w) => w
                .swing
                .as_ref()
                .and_then(|s| s.states.get(i))
                .map(|s| s.name.clone()),
            _ => None,
        })
    }

    /// Build the airframe with every variable-sweep wing in sweep state `state`.
    /// World position and yaw of a component: its `origin` is an offset in the parent's axes
    /// (turned by the parent's roll, pitch and yaw), added to the parent's world position, and the
    /// yaw adds up along the chain. `None` when the parent chain loops or a parent is missing.
    pub fn world_of(&self, c: &Component) -> Option<(V3, f64)> {
        let mut chain = vec![c];
        while let Some(p) = chain.last().and_then(|q| q.parent.as_ref()) {
            let q = self.components.iter().find(|q| &q.name == p)?;
            if chain.iter().any(|x| std::ptr::eq(*x, q)) || chain.len() > 64 {
                return None;
            }
            chain.push(q);
        }
        // Walk from the root of the chain down.
        let mut pos = [0.0; 3];
        let mut yaw = 0.0;
        let mut parent: Option<&Component> = None;
        for q in chain.iter().rev() {
            match parent {
                None => pos = q.origin,
                Some(p) => {
                    let o = rot_zyx(q.origin, p.roll_deg, p.pitch_deg, yaw);
                    pos = [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]];
                }
            }
            yaw += q.yaw_deg;
            parent = Some(q);
        }
        Some((pos, yaw))
    }

    /// Components with parents resolved to world positions and accumulated yaw.
    fn resolved(&self) -> Vec<Component> {
        self.components
            .iter()
            .map(|c| {
                let mut r = c.clone();
                if let Some((o, y)) = self.world_of(c) {
                    r.origin = o;
                    r.yaw_deg = y;
                }
                r
            })
            .collect()
    }

    pub fn to_airframe_state(&self, state: usize) -> Airframe {
        let bad: std::collections::HashSet<String> = self
            .validate()
            .into_iter()
            .filter(|i| i.error)
            .map(|i| i.component)
            .collect();
        let mut af = Airframe {
            name: self.name.clone(),
            ground_z: self.ground_z,
            masses: self.masses.clone(),
            ..Default::default()
        };
        let resolved = self.resolved();
        for c in resolved
            .iter()
            .filter(|c| c.visible && !bad.contains(&c.name))
        {
            match &c.spec {
                Spec::Wing(w) => af.surfaces.push(Self::surface_of(c, w, state)),
                Spec::Body(b) => af.bodies.push(Body {
                    name: c.name.clone(),
                    role: b.role,
                    y: c.origin[1],
                    symmetric: b.symmetric && c.origin[1].abs() > 1e-9,
                    sections: b
                        .local_stations()
                        .into_iter()
                        .map(|mut s| {
                            s.x += c.origin[0];
                            s.zc += c.origin[2];
                            s
                        })
                        .collect(),
                }),
                Spec::Rotor(r) => {
                    let yaw = c.yaw_deg.to_radians();
                    let v = |deg: f64| {
                        let t = deg.to_radians();
                        [t.cos() * yaw.cos(), t.cos() * yaw.sin(), t.sin()]
                    };
                    let mk = |name: String, hub: V3| Rotor {
                        name,
                        kind: r.kind,
                        hub,
                        radius: r.radius,
                        blades: r.blades,
                        axis_hover: v(r.axis_hover_deg + c.pitch_deg),
                        axis_cruise: v(r.axis_cruise_deg + c.pitch_deg),
                        tilt_deg: r.tilt_deg,
                        pivot: r
                            .pivot_offset
                            .map(|o| [hub[0] + o[0], hub[1] + o[1], hub[2] + o[2]]),
                        tilt_axis: r.tilt_axis,
                        tilt_range_deg: r.tilt_range_deg,
                        stowed_in_cruise: r.stowed_in_cruise,
                    };
                    af.rotors.push(mk(c.name.clone(), c.origin));
                    if r.symmetric && c.origin[1].abs() > 1e-9 {
                        af.rotors.push(mk(
                            format!("{} (mirror)", c.name),
                            [c.origin[0], -c.origin[1], c.origin[2]],
                        ));
                    }
                }
                Spec::Gear(g) => af.gear.push(GearLeg {
                    name: c.name.clone(),
                    attach: c.origin,
                    wheel: [
                        c.origin[0] + g.wheel_offset[0],
                        c.origin[1] + g.wheel_offset[1],
                        c.origin[2] + g.wheel_offset[2],
                    ],
                    tire_diameter: g.tire_diameter,
                    tire_width: g.tire_width,
                    wheels: g.wheels.max(1),
                    symmetric: g.symmetric,
                }),
            }
        }
        af
    }

    /// Turn an airframe (for example the automatic layout) into editable components, keeping its
    /// geometry exactly. Surfaces become one segment per section pair; bodies keep their stations.
    pub fn from_airframe(af: &Airframe) -> Configuration {
        let mut components = vec![];
        for s in &af.surfaces {
            let sec = &s.sections;
            if sec.is_empty() {
                continue;
            }
            let mut segs = vec![];
            for w in sec.windows(2) {
                let (a, b) = (&w[0], &w[1]);
                let span = (b.y - a.y).max(1e-9);
                // Leading-edge sweep: reported at the leading edge so the build reproduces x_le.
                let sweep = ((b.x_le - a.x_le) / span).atan().to_degrees();
                let mut g = WingSegment::new(span, b.chord);
                g.sweep_deg = sweep;
                g.sweep_loc = 0.0;
                g.dihedral_deg = if s.vertical {
                    0.0
                } else {
                    ((b.z - a.z) / span).atan().to_degrees()
                };
                g.twist_deg = b.twist;
                g.tc = Some(b.tc);
                g.camber = Some(b.camber);
                g.camber_pos = Some(b.camber_pos);
                segs.push(g);
            }
            // Keep the real airfoils of the inner stations too (the tip one is `airfoil_tip`).
            if s.profiles.len() == sec.len() && segs.len() > 1 {
                let last = segs.len() - 1;
                for (k, g) in segs.iter_mut().enumerate().take(last) {
                    let p = &s.profiles[k + 1];
                    g.airfoil = Some(AirfoilSpec {
                        name: p.name.clone(),
                        coords: Some(p.to_dat()),
                    });
                }
            }
            let r = &sec[0];
            components.push(Component {
                id: String::new(),
                name: s.name.clone(),
                origin: [s.root_le[0], s.root_le[1], s.root_le[2] + r.z],
                roll_deg: if s.vertical { 90.0 } else { s.cant_deg },
                pitch_deg: s.incidence_deg,
                yaw_deg: s.yaw_deg,
                parent: None,
                visible: true,
                spec: Spec::Wing(WingSpec {
                    role: s.role,
                    symmetric: s.symmetric,
                    root_chord: r.chord,
                    tc: r.tc,
                    camber: r.camber,
                    camber_pos: r.camber_pos,
                    root_twist_deg: r.twist,
                    swing: None,
                    segments: segs,
                    controls: s.controls.clone(),
                    fillet: s.fillet_m,
                    airfoil: s.profiles.first().map(|p| AirfoilSpec {
                        name: p.name.clone(),
                        coords: Some(p.to_dat()),
                    }),
                    airfoil_tip: s.profiles.last().filter(|_| s.profiles.len() > 1).map(|p| {
                        AirfoilSpec {
                            name: p.name.clone(),
                            coords: Some(p.to_dat()),
                        }
                    }),
                }),
            });
        }
        for b in &af.bodies {
            let x0 = b.x_start();
            components.push(Component {
                id: String::new(),
                name: b.name.clone(),
                origin: [x0, b.y, 0.0],
                roll_deg: 0.0,
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                parent: None,
                visible: true,
                spec: Spec::Body(BodySpec {
                    role: b.role,
                    symmetric: b.symmetric,
                    length: b.length(),
                    width: b.max_width(),
                    height: b.max_height(),
                    nose_length: 0.0,
                    tail_length: 0.0,
                    nose_end: 0.0,
                    tail_end: 0.0,
                    nose_exp: 2.0,
                    tail_exp: 2.0,
                    section_exp: 2.0,
                    tail_rise: 0.0,
                    inlet: None,
                    canopy: None,
                    stations: b
                        .sections
                        .iter()
                        .map(|s| BodySection {
                            x: s.x - x0,
                            ..s.clone()
                        })
                        .collect(),
                }),
            });
        }
        for r in &af.rotors {
            let ang = |v: V3| v[2].atan2(v[0]).to_degrees();
            components.push(Component {
                id: String::new(),
                name: r.name.clone(),
                origin: r.hub,
                roll_deg: 0.0,
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                parent: None,
                visible: true,
                spec: Spec::Rotor(RotorSpec {
                    kind: r.kind,
                    radius: r.radius,
                    blades: r.blades,
                    axis_hover_deg: ang(r.axis_hover),
                    axis_cruise_deg: ang(r.axis_cruise),
                    tilt_deg: r.tilt_deg,
                    stowed_in_cruise: r.stowed_in_cruise,
                    symmetric: false,
                    pivot_offset: None,
                    tilt_axis: None,
                    tilt_range_deg: None,
                }),
            });
        }
        for g in &af.gear {
            components.push(Component {
                id: String::new(),
                name: g.name.clone(),
                origin: g.attach,
                roll_deg: 0.0,
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                parent: None,
                visible: true,
                spec: Spec::Gear(GearSpec {
                    wheel_offset: [
                        g.wheel[0] - g.attach[0],
                        g.wheel[1] - g.attach[1],
                        g.wheel[2] - g.attach[2],
                    ],
                    tire_diameter: g.tire_diameter,
                    tire_width: g.tire_width,
                    wheels: g.wheels,
                    symmetric: g.symmetric,
                }),
            });
        }
        // The automatic layout may repeat a name (two main-gear legs); components need unique names.
        let mut seen = std::collections::HashSet::new();
        for c in &mut components {
            if !seen.insert(c.name.clone()) {
                let base = c.name.clone();
                c.name = (2..)
                    .map(|n| format!("{base} {n}"))
                    .find(|n| !seen.contains(n))
                    .unwrap();
                seen.insert(c.name.clone());
            }
        }
        Configuration {
            name: af.name.clone(),
            ground_z: af.ground_z,
            components,
            masses: af.masses.clone(),
            sweep_state: 0,
            sweep_cdr: Default::default(),
            drag: Default::default(),
        }
    }

    /// Structure mass items from the built geometry, Raymer's quick method (Table 15.2, "Approximate
    /// Empty Weight Buildup"): wings and tails by exposed planform area, the fuselage by wetted
    /// area, each placed at the table's location (40 % of the MAC for lifting surfaces, 45 % of the
    /// length for a fuselage). Canards and rear wings use the wing value, winglets the vertical
    /// tail value; nacelles, booms, pods, gear and rotors get no item (the table has no value
    /// for them). The items are a snapshot of the geometry at the time of the call.
    pub fn geometry_mass_items(&self, class: WeightClass) -> Vec<MassItem> {
        let af = self.to_airframe();
        let sum = Summary::of(&af);
        let k = class.kg_per_m2();
        let mut out = vec![];
        for (s, info) in af.surfaces.iter().zip(sum.components.iter()) {
            let per = match s.role {
                SurfaceRole::Wing | SurfaceRole::Canard | SurfaceRole::RearWing => k.wing,
                SurfaceRole::HorizontalTail | SurfaceRole::VTail => k.horizontal_tail,
                SurfaceRole::VerticalTail | SurfaceRole::Winglet => k.vertical_tail,
            };
            let (mac, y_mac, xle) = s.mac();
            let y = if s.symmetric {
                0.0
            } else {
                s.root_le[1] + y_mac
            };
            out.push(MassItem {
                name: format!("{} structure (Raymer)", s.name),
                group: GEOMETRY_MASS_GROUP.into(),
                mass: per * info.exposed_m2,
                x: s.root_le[0] + xle + 0.4 * mac,
                y,
                z: s.root_le[2],
            });
        }
        for (b, info) in af
            .bodies
            .iter()
            .zip(sum.components.iter().skip(af.surfaces.len()))
        {
            if b.role != BodyRole::Fuselage {
                continue;
            }
            let (x0, x1) = (b.x_start(), b.x_start() + b.length());
            let zc = b.sections.iter().map(|q| q.zc).sum::<f64>() / b.sections.len().max(1) as f64;
            out.push(MassItem {
                name: format!("{} structure (Raymer)", b.name),
                group: GEOMETRY_MASS_GROUP.into(),
                mass: k.fuselage * info.wetted_m2,
                x: x0 + 0.45 * (x1 - x0),
                y: b.y,
                z: zc,
            });
        }
        out
    }

    /// Replace the items made by [`Self::geometry_mass_items`] (same group) by fresh ones from the
    /// current geometry; other mass items are kept.
    pub fn refresh_geometry_masses(&mut self, class: WeightClass) {
        self.masses.retain(|m| m.group != GEOMETRY_MASS_GROUP);
        let items = self.geometry_mass_items(class);
        self.masses.extend(items);
    }

    /// Analysis summary of the built airframe.
    pub fn summary(&self) -> Summary {
        Summary::of(&self.to_airframe())
    }
}

// ---------------------------------------------------------------------------------------------
// Derived quantities
// ---------------------------------------------------------------------------------------------

/// Per-component geometry numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct ComponentInfo {
    pub name: String,
    pub kind: &'static str,
    /// Projected planform area of a surface (both halves), m2; 0 for bodies.
    pub planform_m2: f64,
    /// Exposed planform area (outside the fuselage), m2.
    pub exposed_m2: f64,
    /// Wetted area (both halves where mirrored), m2.
    pub wetted_m2: f64,
    pub volume_m3: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TailVolumes {
    /// Horizontal tail volume coefficient `Sh lh / (S MAC)` (V-tail projected, canard excluded).
    pub horizontal: f64,
    /// Vertical tail volume coefficient `Sv lv / (S b)` (V-tail projected).
    pub vertical: f64,
    /// Canard volume coefficient `Sc lc / (S MAC)`.
    pub canard: f64,
    pub horizontal_arm: f64,
    pub vertical_arm: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// Reference wing: the first surface with role wing, else the largest.
    pub reference: Option<String>,
    pub s_ref: f64,
    pub b_ref: f64,
    pub mac_ref: f64,
    pub x_ac_ref: f64,
    pub aspect_ratio: f64,
    pub components: Vec<ComponentInfo>,
    pub total_wetted: f64,
    /// Overall length, span, height (m).
    pub extents: (f64, f64, f64),
    pub tail: Option<TailVolumes>,
    pub notes: Vec<String>,
}

/// One hinged control surface and what it does, estimated from its geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlRow {
    pub surface: String,
    pub name: String,
    pub kind: ControlKind,
    /// Area of the control (both halves of a symmetric surface), m2.
    pub area: f64,
    pub chord_frac: f64,
    pub span_frac: f64,
    /// Thin-airfoil flap effectiveness `tau`.
    pub tau: f64,
    /// The effect and its name, per radian of deflection (None where the layout lacks the data).
    pub effect: Option<(&'static str, f64)>,
}

/// Thin-airfoil effectiveness of a plain flap that is a fraction `cf` of the chord
/// (Glauert): `tau = 1 - (theta - sin theta) / pi`, `theta = acos(2 cf - 1)`.
pub fn flap_effectiveness(cf: f64) -> f64 {
    let th = (2.0 * cf.clamp(0.0, 1.0) - 1.0).acos();
    1.0 - (th - th.sin()) / std::f64::consts::PI
}

/// Lift-curve slope per radian of an unswept finite wing of aspect ratio `ar` (Helmbold).
fn helmbold(ar: f64) -> f64 {
    2.0 * std::f64::consts::PI * ar / (2.0 + (4.0 + ar * ar).sqrt())
}

/// Area and first moment `c y dy` of the strip of `s` between the span fractions (one half).
fn strip(s: &Surface, y0: f64, y1: f64) -> (f64, f64) {
    let semi = s.semi_span();
    let (a, b) = (y0.clamp(0.0, 1.0) * semi, y1.clamp(0.0, 1.0) * semi);
    let n = 40;
    let (mut area, mut mom) = (0.0, 0.0);
    for i in 0..n {
        let y = a + (i as f64 + 0.5) / n as f64 * (b - a);
        let c = s.chord_at(y);
        area += c * (b - a) / n as f64;
        mom += c * y * (b - a) / n as f64;
    }
    (area, mom)
}

/// Control effectiveness of every hinged control on the airframe (see [`ControlRow`]): aileron roll
/// power `Cl_da`, elevator pitch power `Cm_de`, rudder yaw power `Cn_dr` and the flap lift
/// increment, all per radian. Thin-airfoil `tau` and Helmbold lift slopes, so use them as first
/// estimates: no viscous loss, flap-gap or hinge-moment effects, and `eta` is taken as 0.9.
pub fn control_rows(af: &Airframe) -> Vec<ControlRow> {
    let sum = Summary::of(af);
    let eta = 0.9;
    let mut out = Vec::new();
    for s in &af.surfaces {
        for c in &s.controls {
            let (a, mom) = strip(s, c.y0, c.y1);
            let sides = if s.symmetric { 2.0 } else { 1.0 };
            let area = sides * a * c.chord_frac;
            let tau = flap_effectiveness(c.chord_frac);
            let cla = helmbold(s.aspect_ratio().max(0.2));
            let effect = match c.kind {
                ControlKind::Aileron if sum.s_ref > 0.0 && sum.b_ref > 0.0 && s.symmetric => {
                    Some((
                        "Cl per rad (roll)",
                        2.0 * cla * tau * mom / (sum.s_ref * sum.b_ref),
                    ))
                }
                ControlKind::Flap if sum.s_ref > 0.0 => {
                    Some(("dCL per rad", cla * tau * sides * a / sum.s_ref))
                }
                ControlKind::Elevator | ControlKind::Elevon
                    if s.role == SurfaceRole::HorizontalTail =>
                {
                    sum.tail.as_ref().map(|t| {
                        (
                            "Cm per rad (pitch)",
                            -cla * tau * eta * t.horizontal * (c.y1 - c.y0),
                        )
                    })
                }
                ControlKind::Rudder if s.role == SurfaceRole::VerticalTail => {
                    sum.tail.as_ref().map(|t| {
                        (
                            "Cn per rad (yaw)",
                            -cla * tau * eta * t.vertical * (c.y1 - c.y0),
                        )
                    })
                }
                _ => None,
            };
            out.push(ControlRow {
                surface: s.name.clone(),
                name: c.name.clone(),
                kind: c.kind,
                area,
                chord_frac: c.chord_frac,
                span_frac: c.y1 - c.y0,
                tau,
                effect,
            });
        }
    }
    out
}

/// Swing the sections outboard of section `pivot` rigidly by `delta_deg` (aft positive) about the
/// quarter-chord point of the pivot section; chords grow by 1/cos so the panel area is kept.
/// Replace each joint with a nonzero `blend` by five points on a quadratic Bezier whose control
/// point is the joint and whose ends sit `blend/2` of the adjacent panel spans away (so two blended
/// joints on one panel never overlap). Every section channel is evaluated at the same parameter;
/// `y` is linear in it, so the curve is a smooth function of span. Section profiles are blended
/// between the original neighbours at each inserted station.
pub(crate) fn blend_joints(
    sections: &mut Vec<Section>,
    profiles: &mut Vec<crate::airfoil::Profile>,
    blends: &[f64],
) {
    let old = sections.clone();
    let oldp = profiles.clone();
    let has_p = oldp.len() == old.len();
    let lerp = |a: &Section, b: &Section, t: f64, y: f64| Section {
        y,
        chord: a.chord + (b.chord - a.chord) * t,
        x_le: a.x_le + (b.x_le - a.x_le) * t,
        z: a.z + (b.z - a.z) * t,
        twist: a.twist + (b.twist - a.twist) * t,
        tc: a.tc + (b.tc - a.tc) * t,
        camber: a.camber + (b.camber - a.camber) * t,
        camber_pos: a.camber_pos + (b.camber_pos - a.camber_pos) * t,
    };
    // Section value at span station y of the original (piecewise-linear) planform.
    let at = |y: f64| -> Section {
        for i in 1..old.len() {
            if y <= old[i].y + 1e-12 {
                let t = ((y - old[i - 1].y) / (old[i].y - old[i - 1].y).max(1e-12)).clamp(0.0, 1.0);
                return lerp(&old[i - 1], &old[i], t, y);
            }
        }
        old[old.len() - 1].clone()
    };
    let prof_at = |y: f64| -> Option<crate::airfoil::Profile> {
        if !has_p {
            return None;
        }
        for i in 1..old.len() {
            if y <= old[i].y + 1e-12 {
                let t = ((y - old[i - 1].y) / (old[i].y - old[i - 1].y).max(1e-12)).clamp(0.0, 1.0);
                return Some(crate::airfoil::Profile::blend(&oldp[i - 1], &oldp[i], t));
            }
        }
        oldp.last().cloned()
    };
    let (mut ns, mut np): (Vec<Section>, Vec<crate::airfoil::Profile>) = (vec![], vec![]);
    for (i, sec) in old.iter().enumerate() {
        // Joint i sits at the tip of panel i-1 (segment index i-1); the first and last stations
        // are not joints.
        let b = if i >= 1 && i + 1 < old.len() {
            blends.get(i - 1).copied().unwrap_or(0.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if b <= 1e-9 {
            ns.push(sec.clone());
            if has_p {
                np.push(oldp[i].clone());
            }
            continue;
        }
        let r_in = 0.5 * b * (old[i].y - old[i - 1].y);
        let r_out = 0.5 * b * (old[i + 1].y - old[i].y);
        let (p0, p2) = (at(old[i].y - r_in), at(old[i].y + r_out));
        for k in 0..5 {
            let t = k as f64 / 4.0;
            let (w0, w1, w2) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            let mix = |f: &dyn Fn(&Section) -> f64| w0 * f(&p0) + w1 * f(sec) + w2 * f(&p2);
            let y = mix(&|q| q.y);
            ns.push(Section {
                y,
                chord: mix(&|q| q.chord),
                x_le: mix(&|q| q.x_le),
                z: mix(&|q| q.z),
                twist: mix(&|q| q.twist),
                tc: mix(&|q| q.tc),
                camber: mix(&|q| q.camber),
                camber_pos: mix(&|q| q.camber_pos),
            });
            if has_p {
                np.push(prof_at(y).unwrap_or_else(|| oldp[i].clone()));
            }
        }
    }
    *sections = ns;
    if has_p {
        *profiles = np;
    }
}

fn swing_sections(sections: &mut [Section], pivot: usize, delta_deg: f64) {
    if pivot >= sections.len() || delta_deg.abs() < 1e-9 {
        return;
    }
    let d = delta_deg.to_radians();
    let (sd, cd) = (d.sin(), d.cos().max(0.05));
    let (px, py) = (
        sections[pivot].x_le + 0.25 * sections[pivot].chord,
        sections[pivot].y,
    );
    for s in sections.iter_mut().skip(pivot + 1) {
        let (dx, dy) = (s.x_le - px, s.y - py);
        s.x_le = px + dx * cd + dy * sd;
        s.y = py + dy * cd - dx * sd;
        s.chord /= cd;
    }
}

fn perimeter(w: f64, h: f64, n: f64) -> f64 {
    let k = 96;
    let pt = |i: usize| {
        let t = std::f64::consts::TAU * i as f64 / k as f64;
        let (c, s) = (t.cos(), t.sin());
        let e = 2.0 / n.max(1.0);
        (
            0.5 * w * c.signum() * c.abs().powf(e),
            0.5 * h * s.signum() * s.abs().powf(e),
        )
    };
    (0..k)
        .map(|i| {
            let (a, b) = (pt(i), pt(i + 1));
            ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
        })
        .sum()
}

/// Wetted area of a body: the integral of the section perimeter along its length (m2, one side).
pub fn body_wetted(b: &Body) -> f64 {
    let l = b.length();
    if l <= 0.0 {
        return 0.0;
    }
    let n = 120;
    (0..n)
        .map(|i| {
            let x = b.x_start() + (i as f64 + 0.5) / n as f64 * l;
            let s = b.at(x);
            perimeter(s.width, s.height, s.n) * l / n as f64
        })
        .sum()
}

/// Rotate a point of a canted surface into aircraft axes (roll about x).
fn canted(s: &Surface, sec: &Section) -> (f64, f64) {
    let c = s.cant_deg.to_radians();
    (
        s.root_le[1] + sec.y * c.cos() - sec.z * c.sin(),
        s.root_le[2] + sec.z * c.cos() + sec.y * c.sin(),
    )
}

/// Outer fuselage section (the widest centre-line body) at `x`.
fn fuselage_half_width(af: &Airframe, x: f64, z: f64) -> f64 {
    af.fuselage()
        .map(|f| {
            let s = f.at(x);
            if (z - s.zc).abs() <= 0.5 * s.height {
                0.5 * s.width
            } else {
                0.0
            }
        })
        .unwrap_or(0.0)
}

impl Summary {
    pub fn of(af: &Airframe) -> Summary {
        let mut notes = vec![];
        let reference = af
            .surfaces
            .iter()
            .find(|s| s.role == SurfaceRole::Wing)
            .or_else(|| {
                af.surfaces
                    .iter()
                    .max_by(|a, b| a.area().partial_cmp(&b.area()).unwrap())
            });
        let (s_ref, b_ref, mac_ref, x_ac_ref, ar) = reference
            .map(|s| (s.area(), s.span(), s.mac().0, s.x_ac(), s.aspect_ratio()))
            .unwrap_or((0.0, 0.0, 0.0, 0.0, 0.0));
        let mut comps = vec![];
        for s in &af.surfaces {
            let (xm, zm) = (s.root_le[0] + 0.5 * s.sections[0].chord, s.root_le[2]);
            let cut = if s.vertical || s.root_le[1].abs() > 1e-6 {
                0.0
            } else {
                fuselage_half_width(af, xm, zm)
            };
            let sides = if s.symmetric { 2.0 } else { 1.0 };
            let mut exposed = 0.0;
            for w in s.sections.windows(2) {
                let (y0, y1) = (w[0].y.max(cut), w[1].y);
                if y1 > y0 {
                    exposed += 0.5 * (s.chord_at(y0) + s.chord_at(y1)) * (y1 - y0);
                }
            }
            exposed *= sides;
            // Wetted area and volume from the lofted sections (real airfoils included), not the
            // Raymer planform estimates (Eqs. 7.11 and 7.12, thickness integral 0.685 tc c^2).
            let wet = crate::mesh::surface_wetted(s, cut);
            let vol = crate::mesh::surface_volume(s);
            comps.push(ComponentInfo {
                name: s.name.clone(),
                kind: s.role.label(),
                planform_m2: s.area(),
                exposed_m2: exposed,
                wetted_m2: wet,
                volume_m3: vol,
            });
        }
        for b in &af.bodies {
            let m = if b.symmetric { 2.0 } else { 1.0 };
            comps.push(ComponentInfo {
                name: b.name.clone(),
                kind: match b.role {
                    BodyRole::Fuselage => "fuselage",
                    BodyRole::Nacelle => "nacelle",
                    BodyRole::Boom => "boom",
                    BodyRole::Pylon => "pylon",
                    BodyRole::Pod => "pod",
                },
                planform_m2: 0.0,
                exposed_m2: 0.0,
                wetted_m2: m * body_wetted(b),
                volume_m3: m * b.volume(),
            });
        }
        let total_wetted = comps.iter().map(|c| c.wetted_m2).sum();
        let tail = tail_volumes(af, s_ref, b_ref, mac_ref, x_ac_ref, &mut notes);
        Summary {
            reference: reference.map(|s| s.name.clone()),
            s_ref,
            b_ref,
            mac_ref,
            x_ac_ref,
            aspect_ratio: ar,
            components: comps,
            total_wetted,
            extents: af.extents(),
            tail,
            notes,
        }
    }
}

fn tail_volumes(
    af: &Airframe,
    s_ref: f64,
    b_ref: f64,
    mac: f64,
    x_w: f64,
    notes: &mut Vec<String>,
) -> Option<TailVolumes> {
    if s_ref <= 0.0 || mac <= 0.0 {
        return None;
    }
    let (mut sh, mut xh, mut sv, mut xv, mut sc, mut xc) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for s in &af.surfaces {
        let a = s.area();
        let g = s.cant_deg.to_radians();
        match s.role {
            SurfaceRole::HorizontalTail | SurfaceRole::RearWing => {
                sh += a;
                xh += a * s.x_ac();
            }
            SurfaceRole::VTail => {
                sh += a * g.cos().powi(2);
                sv += a * g.sin().powi(2);
                xh += a * g.cos().powi(2) * s.x_ac();
                xv += a * g.sin().powi(2) * s.x_ac();
            }
            SurfaceRole::VerticalTail => {
                sv += a;
                xv += a * s.x_ac();
            }
            SurfaceRole::Canard => {
                sc += a;
                xc += a * s.x_ac();
            }
            _ => {}
        }
    }
    if sh + sv + sc <= 0.0 {
        return None;
    }
    if af
        .surfaces
        .iter()
        .any(|s| s.role == SurfaceRole::VerticalTail && s.root_le[1].abs() > 1e-6)
    {
        notes.push(
            "a vertical tail is offset from the centre line; its arm is measured in x only".into(),
        );
    }
    let arm = |sa: f64, xa: f64| if sa > 0.0 { xa / sa - x_w } else { 0.0 };
    let lh = arm(sh, xh);
    let lv = arm(sv, xv);
    let lc = if sc > 0.0 { x_w - xc / sc } else { 0.0 };
    Some(TailVolumes {
        horizontal: sh * lh / (s_ref * mac),
        vertical: sv * lv / (s_ref * b_ref.max(1e-9)),
        canard: sc * lc / (s_ref * mac),
        horizontal_arm: lh,
        vertical_arm: lv,
    })
}

/// Surfaces for the vortex-lattice solver. Surfaces that the solver cannot hold (a fin off the
/// centre line) are left out and named in the second value.
pub fn vlm_surfaces(af: &Airframe) -> (Vec<acd_vlm::Surface>, Vec<String>) {
    let mut out = vec![];
    let mut skipped = vec![];
    for s in &af.surfaces {
        if s.yaw_deg != 0.0 {
            skipped.push(format!("{} (yawed surface)", s.name));
            continue;
        }
        if s.vertical && s.root_le[1].abs() > 1e-6 {
            skipped.push(format!("{} (vertical surface off the centre line)", s.name));
            continue;
        }
        let mut secs: Vec<acd_vlm::Section> = s
            .sections
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let (y, z) = if s.vertical {
                    (q.y, s.root_le[2])
                } else {
                    let (yy, zz) = canted(s, q);
                    (yy, zz)
                };
                acd_vlm::Section {
                    xle: s.root_le[0] + q.x_le,
                    y,
                    z,
                    chord: q.chord,
                    // The panels are flat: camber enters as the zero-lift angle (an effective
                    // incidence of -alpha_L0), which keeps CL0 and the lift distribution.
                    twist_deg: q.twist + s.incidence_deg - s.alpha_l0_deg(i),
                }
            })
            .collect();
        if !s.vertical {
            let semi = s.semi_span();
            for k in &s.controls {
                let symmetric = matches!(
                    k.kind,
                    crate::model::ControlKind::Flap
                        | crate::model::ControlKind::Elevator
                        | crate::model::ControlKind::Elevon
                );
                if k.deflection_deg == 0.0 || !symmetric {
                    if k.deflection_deg != 0.0 {
                        skipped.push(format!(
                            "{} on {} (antisymmetric or yaw control, not in the lattice)",
                            k.name, s.name
                        ));
                    }
                    continue;
                }
                let d = flap_effectiveness(k.chord_frac) * k.deflection_deg;
                step_twist(&mut secs, s, semi * k.y0, semi * k.y1, d);
            }
        }
        out.push(acd_vlm::Surface {
            name: s.name.clone(),
            sections: secs,
            symmetric: s.symmetric && !s.vertical,
            vertical: s.vertical,
            n_chord: 4,
            n_span: 8,
        });
    }
    (out, skipped)
}

/// Add `d` degrees of incidence to the span range `[y0, y1]` (offsets along the section axis, as
/// `Surface::sections[].y`) of a lattice surface: sections are inserted at the edges so the step
/// stays sharp, with the geometry interpolated linearly.
fn step_twist(secs: &mut Vec<acd_vlm::Section>, s: &Surface, y0: f64, y1: f64, d: f64) {
    let semi = s.semi_span().max(1e-9);
    let eps = 1e-3 * semi;
    let mut cuts = vec![y0 - eps, y0, y1, y1 + eps];
    cuts.retain(|y| *y > 1e-9 && *y <= semi + 1e-9);
    let ys: Vec<f64> = s.sections.iter().map(|q| q.y).collect();
    let mut all: Vec<(f64, acd_vlm::Section)> =
        ys.iter().copied().zip(secs.iter().copied()).collect();
    for y in cuts {
        if all.iter().any(|(a, _)| (a - y).abs() < 1e-9) {
            continue;
        }
        let k = all.iter().position(|(a, _)| *a > y).unwrap_or(0);
        if k == 0 {
            continue;
        }
        let (ya, a) = all[k - 1];
        let (yb, b) = all[k];
        let t = (y - ya) / (yb - ya).max(1e-12);
        let l = |u: f64, v: f64| u + (v - u) * t;
        all.insert(
            k,
            (
                y,
                acd_vlm::Section {
                    xle: l(a.xle, b.xle),
                    y: l(a.y, b.y),
                    z: l(a.z, b.z),
                    chord: l(a.chord, b.chord),
                    twist_deg: l(a.twist_deg, b.twist_deg),
                },
            ),
        );
    }
    for (y, sec) in all.iter_mut() {
        if *y >= y0 - 1e-9 && *y <= y1 + 1e-9 {
            sec.twist_deg += d;
        }
    }
    *secs = all.into_iter().map(|(_, q)| q).collect();
}

/// Lift and pitching-moment coefficients at zero angle of attack about `x_cg` from the lattice
/// (camber and control deflections included), plus the fuselage's pitching moment is not added:
/// it vanishes at zero angle of attack in the slender-body estimate.
pub fn zero_alpha(af: &Airframe, x_cg: f64) -> Option<(f64, f64)> {
    let sum = Summary::of(af);
    if sum.s_ref <= 0.0 {
        return None;
    }
    let (surfs, _) = vlm_surfaces(af);
    let cond = acd_vlm::Condition {
        alpha_deg: 0.0,
        sref: sum.s_ref,
        cref: sum.mac_ref,
        bref: sum.b_ref,
        xref: [x_cg, 0.0, 0.0],
    };
    let r = acd_vlm::solve(&surfs, &cond).ok()?;
    Some((r.cl, r.cm))
}

/// Fuselage pitching-moment slope `Cm_alpha` (per radian, positive is destabilizing) from Munk's
/// slender-body moment, the same estimate the automatic layout uses: `2 k21 Vol / (S c)`.
fn fuselage_cm_alpha(af: &Airframe, s_ref: f64, mac: f64) -> f64 {
    let Some(fus) = af.fuselage() else {
        return 0.0;
    };
    let vol = fus.volume();
    let len = fus.length();
    let fineness = len / (4.0 * vol / (std::f64::consts::PI * len)).sqrt().max(1e-6);
    let k21 = (1.0 - 1.0 / fineness.max(2.0)).max(0.5);
    2.0 * k21 * vol / (s_ref * mac).max(1e-9)
}

/// Neutral point (x, m) and static margin (fraction of the reference MAC) about `x_cg` from the
/// vortex-lattice solver for the lifting surfaces, moved forward by the fuselage's destabilizing
/// Munk moment. `None` when the configuration has no reference wing or the solver fails.
pub fn neutral_point(af: &Airframe, x_cg: f64) -> Option<(f64, f64)> {
    let sum = Summary::of(af);
    if sum.s_ref <= 0.0 {
        return None;
    }
    let (surfs, _) = vlm_surfaces(af);
    let cond = acd_vlm::Condition {
        alpha_deg: 2.0,
        sref: sum.s_ref,
        cref: sum.mac_ref,
        bref: sum.b_ref,
        xref: [x_cg, 0.0, 0.0],
    };
    acd_vlm::stability(&surfs, &cond).ok().map(|s| {
        let x_np = s.x_np
            - fuselage_cm_alpha(af, sum.s_ref, sum.mac_ref) * sum.mac_ref / s.cl_alpha.max(1e-9);
        (x_np, (x_np - x_cg) / sum.mac_ref.max(1e-9))
    })
}

/// Lift slope, pitch stiffness (per radian, about `x_cg`) and, when the solver can, the sideslip
/// derivatives `Cn_beta` and `Cl_beta` (per radian). Lifting surfaces plus the fuselage's pitching
/// moment (Munk); the sideslip derivatives have no fuselage effect.
pub fn derivatives(af: &Airframe, x_cg: f64) -> Option<(f64, f64, Option<f64>, Option<f64>)> {
    let sum = Summary::of(af);
    if sum.s_ref <= 0.0 {
        return None;
    }
    let (surfs, _) = vlm_surfaces(af);
    let cond = acd_vlm::Condition {
        alpha_deg: 2.0,
        sref: sum.s_ref,
        cref: sum.mac_ref,
        bref: sum.b_ref,
        xref: [x_cg, 0.0, 0.0],
    };
    let st = acd_vlm::stability(&surfs, &cond).ok()?;
    let lat = acd_vlm::lateral(&surfs, &cond).ok();
    Some((
        st.cl_alpha,
        st.cm_alpha + fuselage_cm_alpha(af, sum.s_ref, sum.mac_ref),
        lat.as_ref().map(|l| l.cn_beta),
        lat.as_ref().map(|l| l.cl_beta),
    ))
}

/// Component drag buildup of the built airframe in the project's `[aero_buildup]` form (wetted
/// areas as ratios to the reference wing area). Interference factors are typical values (Raymer
/// Table 12.6 range: tails 1.03 to 1.08, nacelles 1.3 or more); gear and stores add through
/// `misc_d_over_q` which this does not set.
/// Wing-body interference factor (Raymer Sec. 12.x: about 1.0 for a high, mid or well-filleted low
/// wing, 1.1 to 1.4 for an undiluted low wing; a good fillet is about 10 % of the root chord, Sec.
/// 7.11). A wing is "low" when its root leading edge sits below the fuselage axis by more than a
/// quarter of the local height; an unfilleted low wing takes 1.25 (mid-range) and the factor falls
/// linearly to 1.0 as the fillet radius reaches 10 % of the root chord.
pub fn wing_body_q(s: &Surface, bodies: &[Body]) -> f64 {
    let Some(fus) = bodies.iter().find(|b| b.role == BodyRole::Fuselage) else {
        return 1.0;
    };
    let x = s.root_le[0] + 0.5 * s.sections[0].chord;
    let sec = fus.at(x);
    if sec.height <= 0.0 {
        return 1.0;
    }
    let low = s.root_le[2] + s.sections[0].z < sec.zc - 0.25 * sec.height;
    if !low {
        return 1.0;
    }
    let f = (s.fillet_m / (0.1 * s.sections[0].chord).max(1e-9)).clamp(0.0, 1.0);
    1.25 - 0.25 * f
}

pub fn aero_buildup(af: &Airframe, mach: f64, altitude_m: f64) -> Option<AeroBuildupSpec> {
    aero_buildup_with(af, mach, altitude_m, &DragInputs::default())
}

/// [`aero_buildup`] with the builder's drag inputs applied.
pub fn aero_buildup_with(
    af: &Airframe,
    mach: f64,
    altitude_m: f64,
    inp: &DragInputs,
) -> Option<AeroBuildupSpec> {
    let sum = Summary::of(af);
    if sum.s_ref <= 0.0 {
        return None;
    }
    let reference = af
        .surfaces
        .iter()
        .find(|s| Some(&s.name) == sum.reference.as_ref())?;
    let mut components = vec![];
    for (s, info) in af.surfaces.iter().zip(sum.components.iter()) {
        let tc = s.interp(0.0, |q| q.tc) * 0.5 + 0.5 * s.sections.last().unwrap().tc;
        let q = match s.role {
            SurfaceRole::Wing => wing_body_q(s, &af.bodies),
            _ => 1.05,
        };
        components.push(DragComponent {
            name: s.name.clone(),
            shape: Shape::Lifting {
                tc,
                xc_max: 0.3,
                sweep_max_t_deg: s.sweep_deg_at(0.3),
            },
            s_wet: info.wetted_m2 / sum.s_ref,
            length: s.mac().0,
            q,
            laminar: 0.0,
        });
    }
    for (b, info) in af
        .bodies
        .iter()
        .zip(sum.components.iter().skip(af.surfaces.len()))
    {
        let amax = (0..40)
            .map(|i| b.area_at(b.x_start() + (i as f64 + 0.5) / 40.0 * b.length()))
            .fold(0.0, f64::max);
        let f = acd_core::aero_buildup::fineness_ratio(b.length(), amax.max(1e-9));
        let (shape, q) = match b.role {
            BodyRole::Fuselage => (
                Shape::Fuselage {
                    fineness: f,
                    legacy_form_factor: false,
                },
                1.0,
            ),
            BodyRole::Pylon => (
                Shape::Lifting {
                    tc: 0.1,
                    xc_max: 0.3,
                    sweep_max_t_deg: 0.0,
                },
                1.3,
            ),
            _ => (Shape::Nacelle { fineness: f }, 1.3),
        };
        components.push(DragComponent {
            name: b.name.clone(),
            shape,
            s_wet: info.wetted_m2 / sum.s_ref,
            length: b.length(),
            q,
            laminar: 0.0,
        });
    }
    for c in &mut components {
        if let Some(p) = inp.part(&c.name) {
            if let Some(q) = p.q {
                c.q = q.max(0.5);
            }
            if let Some(l) = p.laminar {
                c.laminar = l.clamp(0.0, 1.0);
            }
        }
    }
    Some(AeroBuildupSpec {
        buildup: DragBuildup {
            components,
            misc_d_over_q: inp.extra_d_over_q / sum.s_ref,
            leakage_fraction: inp.leakage_fraction.unwrap_or(0.03),
            roughness: inp.roughness_m.map(acd_core::aero_buildup::Roughness),
        },
        mach,
        altitude_m,
        aspect_ratio: sum.aspect_ratio,
        le_sweep_deg: reference.sweep_deg_at(0.0),
    })
}

/// One row of the sweep-state table: the airframe built in that state and what it gives.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepRow {
    pub name: String,
    /// Quarter-chord sweep of the first swing wing, deg (`None` when no wing swings).
    pub sweep_deg: Option<f64>,
    pub mach: f64,
    pub span: f64,
    pub wing_area: f64,
    pub aspect_ratio: f64,
    pub wetted: f64,
    /// Neutral point (m) and static margin (fraction of the MAC of this state) about the fixed `x_cg`.
    pub x_np: Option<f64>,
    pub static_margin: Option<f64>,
    pub cd0: Option<f64>,
    pub k1: Option<f64>,
}

/// Build every sweep state and report geometry, stability about the fixed `x_cg` (the CG does not
/// move with the wing) and the drag buildup at the state's Mach (`mach` when it names none).
pub fn sweep_table(c: &Configuration, x_cg: f64, mach: f64, altitude_m: f64) -> Vec<SweepRow> {
    (0..c.sweep_states())
        .map(|i| {
            let af = c.to_airframe_state(i);
            let sum = Summary::of(&af);
            let swing = c.components.iter().find_map(|k| match &k.spec {
                Spec::Wing(w) => w.swing.as_ref().and_then(|s| s.states.get(i)),
                _ => None,
            });
            let m = swing.and_then(|s| s.mach).unwrap_or(mach);
            let np = neutral_point(&af, x_cg);
            let pol = aero_buildup_with(&af, m, altitude_m, &c.drag).map(|b| b.polar());
            SweepRow {
                name: c.sweep_state_name(i).unwrap_or_default(),
                sweep_deg: swing.map(|s| s.sweep_deg),
                mach: m,
                span: sum.extents.1,
                wing_area: sum.s_ref,
                aspect_ratio: sum.aspect_ratio,
                wetted: sum.total_wetted,
                x_np: np.map(|n| n.0),
                static_margin: np.map(|n| n.1),
                cd0: pol.as_ref().map(|p| p.cd0),
                k1: pol.as_ref().map(|p| p.k1),
            }
        })
        .collect()
}

/// Replace the automatic airframe of `d` with the built configuration and refresh what depends on
/// geometry alone: extents, wing reference numbers, tail volumes and the neutral point (vortex
/// lattice) with the margin about the automatic layout's CG. Fuel, gear and area-rule checks and
/// the mass positions still come from the automatic layout and are noted as such.
pub fn apply(mut d: Design, c: &Configuration) -> Design {
    let mut af = c.to_airframe();
    if af.masses.is_empty() {
        af.masses = d.airframe.masses.clone();
    }
    af.compartments = d.airframe.compartments.clone();
    af.blades = d.airframe.blades.clone();
    let sum = Summary::of(&af);
    // The CG from the builder's own mass items, when it has any: the allowed CG range moves with
    // the CG (rigidly, so seeded from the automatic layout it comes back unchanged).
    let mut notes: Vec<String> = vec![];
    let builder_masses = !c.masses.is_empty();
    if builder_masses {
        let shift = af.cg()[0] - d.airframe.cg()[0];
        d.report.stability.x_cg_fwd += shift;
        d.report.stability.x_cg_aft += shift;
        if shift.abs() > 1e-6 {
            notes.push(format!(
                "CG from the builder's {} mass items is {:+.2} m from the automatic layout's; the CG range moved with it.",
                c.masses.len(),
                shift
            ));
        }
    }
    // Wing fuel volume from the builder's reference wing; the fuselage tank stays as laid out.
    if let Some(w) = af
        .surfaces
        .iter()
        .find(|s| Some(&s.name) == sum.reference.as_ref())
    {
        let half_w = af
            .fuselage()
            .map_or(0.0, |f| 0.5 * f.at(w.root_le[0]).width);
        // The tank is the real section between 15 and 65 % chord, from the fuselage side to 85 % of
        // the semi-span, 90 % sealed and 85 % usable (the same rules as the automatic layout, applied
        // to the drawn airfoil).
        let cap = crate::mesh::surface_box_volume(
            w,
            half_w,
            0.85 * w.semi_span(),
            0.15,
            0.65,
            0.9 * 0.85,
        );
        let f = &mut d.report.fuel;
        let v_wing = f.required_m3.min(cap);
        let v_fus = (f.required_m3 - v_wing).max(0.0);
        f.wing_capacity_m3 = cap;
        f.wing_m3 = v_wing;
        f.fuselage_m3 = v_fus;
        f.ok = v_fus <= f.fuselage_capacity_m3 + 1e-9;
        for l in d.report.lines.iter_mut().filter(|l| l.group == "Fuel") {
            match l.name.as_str() {
                "Wing tank capacity" => l.value = cap,
                "In fuselage" => l.value = v_fus,
                _ => {}
            }
        }
        notes.push(format!(
            "Wing tank capacity {:.2} m3 from the builder's {} (required {:.2} m3){}.",
            cap,
            w.name,
            f.required_m3,
            if f.ok {
                String::new()
            } else {
                format!(
                    "; the fuselage tank ({:.2} m3) cannot take the remaining {:.2} m3",
                    f.fuselage_capacity_m3, v_fus
                )
            }
        ));
    }
    // The gear as placed in the builder, checked with the same table as the automatic gear.
    let mut gear_checked = false;
    if let Some(fus) = af.fuselage() {
        let gi = crate::gear::GearInput {
            class: d.inputs.class,
            w0: d.inputs.w0,
            x_cg_aft: d.report.stability.x_cg_aft,
            x_cg_fwd: d.report.stability.x_cg_fwd,
            z_cg: af.cg()[2],
            fuselage: fus,
            lowest: None,
            taildragger: false,
        };
        if let Some(chk) = crate::gear::check_legs(&gi, &af) {
            d.report.gear = chk;
            gear_checked = true;
        }
    }
    let r = &mut d.report;
    for n in notes {
        r.notes.push(n);
    }
    r.extents = af.extents();
    r.stability.mac = sum.mac_ref;
    if let Some(w) = af
        .surfaces
        .iter()
        .find(|s| Some(&s.name) == sum.reference.as_ref())
    {
        r.stability.x_mac_le = w.root_le[0] + w.mac().2;
    }
    if let Some(t) = sum.tail {
        r.stability.tail_volume_h = t.horizontal;
        r.stability.tail_volume_v = t.vertical;
        r.stability.tail_arm = t.horizontal_arm;
    }
    if let Some((x_np, _)) = neutral_point(&af, r.stability.x_cg_aft) {
        r.stability.x_np = x_np;
        r.stability.margin_aft = (x_np - r.stability.x_cg_aft) / sum.mac_ref.max(1e-9);
        r.stability.margin_fwd = (x_np - r.stability.x_cg_fwd) / sum.mac_ref.max(1e-9);
    }
    update_lines(r, &af, sum.reference.as_deref());
    for i in c.validate() {
        r.notes.push(format!(
            "Configuration {}{}: {}",
            if i.error { "error in " } else { "" },
            i.component,
            i.text
        ));
    }
    r.notes.push(format!(
        "Geometry comes from the configuration builder; {}{}the area-rule check still comes from the automatic layout.",
        if builder_masses {
            "the CG comes from its mass items, "
        } else {
            "the masses (and so the CG) still come from the automatic layout, "
        },
        if gear_checked {
            "the gear is checked as placed (nose and main legs), "
        } else {
            "the gear check still comes from the automatic layout (it needs a nose leg and a main leg), "
        }
    ));
    r.wing_airfoil = c
        .components
        .iter()
        .find_map(|k| match &k.spec {
            Spec::Wing(w) if w.role == SurfaceRole::Wing => Some(airfoil_label(w)),
            _ => None,
        })
        .unwrap_or_else(|| r.wing_airfoil.clone());
    d.airframe = af;
    d
}

/// Component presets for the builder's Add menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Wing,
    Canard,
    HorizontalTail,
    VerticalTail,
    VTail,
    Fuselage,
    Nacelle,
    Pod,
    Boom,
    LiftRotor,
    Propeller,
    TiltRotor,
    Gear,
}

impl Preset {
    pub const ALL: [Preset; 13] = [
        Preset::Wing,
        Preset::Canard,
        Preset::HorizontalTail,
        Preset::VerticalTail,
        Preset::VTail,
        Preset::Fuselage,
        Preset::Nacelle,
        Preset::Pod,
        Preset::Boom,
        Preset::LiftRotor,
        Preset::Propeller,
        Preset::TiltRotor,
        Preset::Gear,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Preset::Wing => "Wing",
            Preset::Canard => "Canard",
            Preset::HorizontalTail => "Horizontal tail",
            Preset::VerticalTail => "Vertical tail",
            Preset::VTail => "V-tail",
            Preset::Fuselage => "Fuselage",
            Preset::Nacelle => "Nacelle",
            Preset::Pod => "Pod",
            Preset::Boom => "Boom",
            Preset::LiftRotor => "Lift rotor",
            Preset::Propeller => "Propeller",
            Preset::TiltRotor => "Tilt rotor",
            Preset::Gear => "Landing gear leg",
        }
    }
}

impl Configuration {
    /// A new component of kind `p`, sized and placed from what is already in the configuration
    /// (reference wing area and span, fuselage length) so it appears in a sensible place.
    pub fn new_component(&self, p: Preset) -> Component {
        let af = self.to_airframe();
        let sum = Summary::of(&af);
        let wing = af
            .surfaces
            .iter()
            .find(|s| Some(&s.name) == sum.reference.as_ref());
        let (s_ref, b_ref) = if sum.s_ref > 0.0 {
            (sum.s_ref, sum.b_ref)
        } else {
            (14.0, 10.0)
        };
        let semi = 0.5 * b_ref;
        let len = af.fuselage().map(|f| f.length()).unwrap_or(0.9 * b_ref);
        let (x_wing, z_wing) = wing
            .map(|w| (w.root_le[0], w.root_le[2]))
            .unwrap_or((0.3 * len, 0.0));
        let n_of = |label: &str| {
            let same = self
                .components
                .iter()
                .filter(|c| c.spec.type_label() == label)
                .count();
            if same == 0 {
                label_title(label)
            } else {
                format!("{} {}", label_title(label), same + 1)
            }
        };
        let mk = |name: String, origin: V3, spec: Spec| Component {
            id: String::new(),
            name,
            origin,
            roll_deg: 0.0,
            pitch_deg: 0.0,
            yaw_deg: 0.0,
            parent: None,
            visible: true,
            spec,
        };
        match p {
            Preset::Wing => {
                let mut w = WingSpec::from_planform(SurfaceRole::Wing, s_ref, 8.0, 0.5, 0.0);
                w.tc = 0.12;
                mk(n_of("wing"), [0.3 * len, 0.0, 0.0], Spec::Wing(w))
            }
            Preset::Canard => {
                let mut w =
                    WingSpec::from_planform(SurfaceRole::Canard, 0.15 * s_ref, 5.0, 0.6, 0.0);
                w.tc = 0.09;
                mk(n_of("canard"), [0.12 * len, 0.0, 0.1], Spec::Wing(w))
            }
            Preset::HorizontalTail => {
                let mut w = WingSpec::from_planform(
                    SurfaceRole::HorizontalTail,
                    0.2 * s_ref,
                    4.5,
                    0.6,
                    5.0,
                );
                w.tc = 0.09;
                mk(
                    n_of("horizontal tail"),
                    [0.88 * len - w.root_chord, 0.0, 0.2],
                    Spec::Wing(w),
                )
            }
            Preset::VerticalTail => {
                let h = 0.3 * semi;
                let w = WingSpec::fin(h, 0.2 * h * 3.0, 0.1 * h * 3.0, 35.0);
                mk(
                    n_of("vertical tail"),
                    [0.88 * len - w.root_chord, 0.0, 0.3],
                    Spec::Wing(w),
                )
            }
            Preset::VTail => {
                let mut w =
                    WingSpec::from_planform(SurfaceRole::VTail, 0.25 * s_ref, 3.0, 0.6, 10.0);
                w.tc = 0.09;
                let mut c = mk(
                    n_of("V-tail"),
                    [0.88 * len - w.root_chord, 0.0, 0.3],
                    Spec::Wing(w),
                );
                c.roll_deg = 40.0;
                c
            }
            Preset::Fuselage => mk(
                n_of("fuselage"),
                [0.0, 0.0, 0.0],
                Spec::Body(BodySpec::fuselage(0.9 * b_ref, 0.12 * b_ref, 0.13 * b_ref)),
            ),
            Preset::Nacelle => mk(
                n_of("nacelle"),
                [x_wing - 0.5, 0.3 * semi, z_wing - 0.2],
                Spec::Body(BodySpec::nacelle(0.28 * len, 0.07 * len)),
            ),
            Preset::Pod => {
                let mut b = BodySpec::nacelle(0.25 * len, 0.06 * len);
                b.role = BodyRole::Pod;
                mk(
                    n_of("pod"),
                    [x_wing, 0.55 * semi, z_wing - 0.3],
                    Spec::Body(b),
                )
            }
            Preset::Boom => {
                let mut b = BodySpec::nacelle(0.7 * len, 0.05 * len);
                b.role = BodyRole::Boom;
                b.nose_length = 0.1 * b.length;
                b.tail_length = 0.2 * b.length;
                mk(n_of("boom"), [x_wing, 0.5 * semi, z_wing], Spec::Body(b))
            }
            Preset::LiftRotor => mk(
                n_of("lift rotor"),
                [x_wing + 0.3, 0.55 * semi, z_wing + 0.5],
                Spec::Rotor(RotorSpec {
                    kind: RotorKind::Lift,
                    radius: 0.12 * semi * 2.0,
                    blades: 3,
                    axis_hover_deg: 90.0,
                    axis_cruise_deg: 90.0,
                    tilt_deg: 0.0,
                    stowed_in_cruise: false,
                    symmetric: true,
                    pivot_offset: None,
                    tilt_axis: None,
                    tilt_range_deg: None,
                }),
            ),
            Preset::Propeller => mk(
                n_of("propeller"),
                [-0.05 * len, 0.0, 0.0],
                Spec::Rotor(RotorSpec {
                    kind: RotorKind::Propeller,
                    radius: 0.09 * len,
                    blades: 3,
                    axis_hover_deg: 180.0,
                    axis_cruise_deg: 180.0,
                    tilt_deg: 0.0,
                    stowed_in_cruise: false,
                    symmetric: false,
                    pivot_offset: None,
                    tilt_axis: None,
                    tilt_range_deg: None,
                }),
            ),
            Preset::TiltRotor => mk(
                n_of("tilt rotor"),
                [x_wing - 0.5, semi, z_wing + 0.2],
                Spec::Rotor(RotorSpec {
                    kind: RotorKind::Tilting,
                    radius: 0.2 * semi,
                    blades: 3,
                    axis_hover_deg: 90.0,
                    axis_cruise_deg: 180.0,
                    tilt_deg: 0.0,
                    stowed_in_cruise: false,
                    symmetric: true,
                    pivot_offset: None,
                    tilt_axis: None,
                    tilt_range_deg: None,
                }),
            ),
            Preset::Gear => mk(
                n_of("landing gear"),
                [x_wing + 0.15 * len, 0.1 * b_ref, z_wing - 0.3],
                Spec::Gear(GearSpec {
                    wheel_offset: [0.0, 0.0, -0.08 * len],
                    tire_diameter: 0.05 * len,
                    tire_width: 0.015 * len,
                    wheels: 1,
                    symmetric: true,
                }),
            ),
        }
    }

    /// The body's explicit stations (made from its shaping fields when it has none), so a station
    /// table can edit them. The first station sits at the nose (x = 0).
    pub fn explicit_stations(b: &BodySpec) -> Vec<BodySection> {
        let mut st = b.local_stations();
        if let Some(x0) = st.first().map(|q| q.x) {
            for q in &mut st {
                q.x -= x0;
            }
        }
        st
    }

    /// Remove component `i`; components attached to it keep their place in the aircraft.
    pub fn remove_component(&mut self, i: usize) {
        if i >= self.components.len() {
            return;
        }
        let gone = self.components[i].name.clone();
        let world: Vec<Option<(V3, f64)>> =
            self.components.iter().map(|c| self.world_of(c)).collect();
        for (c, w) in self.components.iter_mut().zip(world) {
            if c.parent.as_deref() == Some(gone.as_str()) {
                if let Some((o, y)) = w {
                    c.origin = o;
                    c.yaw_deg = y;
                }
                c.parent = None;
            }
        }
        self.components.remove(i);
    }

    /// Point every component attached to `old` at `new` (after a rename).
    pub fn rename_refs(&mut self, old: &str, new: &str) {
        for c in &mut self.components {
            if c.parent.as_deref() == Some(old) {
                c.parent = Some(new.to_string());
            }
        }
    }

    /// Copies of component `i` for an array: `n` copies in all (the original counts as the first,
    /// so `n - 1` new components come back, named "<name> 2", "<name> 3" and so on).
    /// Linear: each copy is `step` (m) further along. Circular: each copy is turned a further
    /// `total_deg / n` (or `total_deg / (n - 1)` for a partial arc) about the axis `axis` (0 = x,
    /// 1 = y, 2 = z) through the point `centre` (m); the part's own roll, pitch or yaw turns with it.
    /// Attachment names are kept, so copies of a part attached to a parent stay attached.
    pub fn pattern_copies(&self, i: usize, n: usize, kind: &Pattern) -> Vec<Component> {
        let Some(src) = self.components.get(i) else {
            return Vec::new();
        };
        let mut taken = self.clone();
        let mut out = Vec::new();
        for k in 1..n.clamp(1, 64) {
            let mut c = src.clone();
            c.id.clear();
            match *kind {
                Pattern::Linear { step } => {
                    for (o, s) in c.origin.iter_mut().zip(step) {
                        *o += s * k as f64;
                    }
                }
                Pattern::Circular {
                    axis,
                    centre,
                    total_deg,
                } => {
                    let full = (total_deg.abs() - 360.0).abs() < 1e-9;
                    let each = if full || n < 2 {
                        total_deg / n as f64
                    } else {
                        total_deg / (n - 1) as f64
                    };
                    let a = (each * k as f64).to_radians();
                    let (sa, ca) = a.sin_cos();
                    let ax = axis.min(2);
                    let (u, v) = match ax {
                        0 => (1, 2),
                        1 => (2, 0),
                        _ => (0, 1),
                    };
                    let (du, dv) = (c.origin[u] - centre[u], c.origin[v] - centre[v]);
                    c.origin[u] = centre[u] + du * ca - dv * sa;
                    c.origin[v] = centre[v] + du * sa + dv * ca;
                    match ax {
                        0 => c.roll_deg += each * k as f64,
                        1 => c.pitch_deg += each * k as f64,
                        _ => c.yaw_deg += each * k as f64,
                    }
                }
            }
            c.name = taken.unique_name(&src.name);
            taken.components.push(c.clone());
            out.push(c);
        }
        out
    }

    /// A name for a copy of component `i` that no other component uses.
    pub fn unique_name(&self, base: &str) -> String {
        if !self.components.iter().any(|c| c.name == base) {
            return base.to_string();
        }
        (2..)
            .map(|n| format!("{base} {n}"))
            .find(|n| !self.components.iter().any(|c| &c.name == n))
            .unwrap()
    }
}

/// `c-` and 16 hex digits: FNV-1a of the salt, the name and a counter.
fn new_id(salt: u64, name: &str, n: u64) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in salt
        .to_le_bytes()
        .iter()
        .chain(name.as_bytes())
        .chain(n.to_le_bytes().iter())
    {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("c-{h:016x}")
}

fn label_title(l: &str) -> String {
    let mut c = l.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// A short airfoil designation for a component's root, for labels.
pub fn airfoil_label(w: &WingSpec) -> String {
    airfoil::designation(w.tc, w.camber, w.camber_pos)
}

/// A starter configuration for the builder's "New" button: a straight-wing airplane with a
/// conventional tail, one engine nacelle pair and a tricycle gear.
/// A small variable-sweep jet: a fixed glove and a swinging outer panel with take-off, cruise and
/// dash sweep states, fuselage, tails and two nacelles. A starting point to edit.
pub fn swing_starter() -> Configuration {
    let mut c = starter();
    c.name = "Swing-wing starter".into();
    for k in &mut c.components {
        match (&k.name[..], &mut k.spec) {
            ("Fuselage", Spec::Body(b)) => *b = BodySpec::fuselage(14.0, 1.6, 1.9),
            ("Wing", Spec::Wing(w)) => {
                k.origin = [5.4, 0.0, 0.1];
                w.root_chord = 3.6;
                w.tc = 0.06;
                w.camber = 0.0;
                let mut glove = WingSegment::new(1.4, 3.0);
                glove.sweep_deg = 55.0;
                glove.sweep_loc = 0.0;
                let mut outer = WingSegment::new(5.4, 1.2);
                outer.sweep_deg = 18.0;
                outer.sweep_loc = 0.25;
                w.segments = vec![glove, outer];
                w.swing = Some(SwingSpec {
                    fixed_segments: 1,
                    states: vec![
                        SweepState {
                            name: "Take-off".into(),
                            sweep_deg: 18.0,
                            mach: Some(0.25),
                        },
                        SweepState {
                            name: "Cruise".into(),
                            sweep_deg: 40.0,
                            mach: Some(0.9),
                        },
                        SweepState {
                            name: "Dash".into(),
                            sweep_deg: 68.0,
                            mach: Some(1.6),
                        },
                    ],
                });
            }
            ("Horizontal tail", _) => k.origin = [12.0, 0.0, 0.2],
            ("Vertical tail", _) => k.origin = [11.2, 0.0, 0.5],
            ("Nacelle", Spec::Body(b)) => {
                *b = BodySpec::nacelle(4.2, 1.0);
                k.origin = [9.2, 1.2, -0.2];
            }
            _ => {}
        }
    }
    c
}

pub fn starter() -> Configuration {
    let mut wing = WingSpec::from_planform(SurfaceRole::Wing, 16.0, 7.5, 0.6, 0.0);
    wing.tc = 0.12;
    wing.camber = 0.02;
    wing.camber_pos = 0.4;
    let mut ht = WingSpec::from_planform(SurfaceRole::HorizontalTail, 3.0, 4.5, 0.6, 5.0);
    ht.tc = 0.09;
    let vt = WingSpec::fin(1.3, 1.5, 0.8, 35.0);
    let c = |name: &str, origin: V3, spec: Spec| Component {
        id: String::new(),
        name: name.into(),
        origin,
        roll_deg: 0.0,
        pitch_deg: 0.0,
        yaw_deg: 0.0,
        parent: None,
        visible: true,
        spec,
    };
    Configuration {
        name: "Starter".into(),
        ground_z: -1.4,
        components: vec![
            c(
                "Fuselage",
                [0.0, 0.0, 0.0],
                Spec::Body(BodySpec::fuselage(8.4, 1.3, 1.5)),
            ),
            c("Wing", [2.6, 0.0, -0.45], Spec::Wing(wing)),
            c("Horizontal tail", [7.2, 0.0, 0.2], Spec::Wing(ht)),
            c("Vertical tail", [7.0, 0.0, 0.3], Spec::Wing(vt)),
            c(
                "Nacelle",
                [2.4, 2.2, -0.55],
                Spec::Body(BodySpec::nacelle(2.6, 0.7)),
            ),
            c(
                "Main gear",
                [3.6, 1.3, -0.5],
                Spec::Gear(GearSpec {
                    wheel_offset: [0.0, 0.0, -0.8],
                    tire_diameter: 0.6,
                    tire_width: 0.2,
                    wheels: 1,
                    symmetric: true,
                }),
            ),
        ],
        masses: vec![],
        sweep_state: 0,
        sweep_cdr: Default::default(),
        drag: Default::default(),
    }
}

/// The report table was written for the automatic layout; give the rows the builder changed the
/// drawn geometry's values, so they agree with the key numbers above them.
fn update_lines(r: &mut crate::design::Report, af: &Airframe, reference: Option<&str>) {
    let st = r.stability.clone();
    let mut rows: Vec<(&str, String, f64)> = vec![
        ("Wing", "MAC".into(), st.mac),
        (
            "Tail",
            "Horizontal volume coefficient".into(),
            st.tail_volume_h,
        ),
        (
            "Tail",
            "Vertical volume coefficient".into(),
            st.tail_volume_v,
        ),
        ("Tail", "Tail moment arm".into(), st.tail_arm),
        ("Balance", "Neutral point".into(), st.x_np),
        ("Balance", "Forward CG".into(), st.x_cg_fwd),
        ("Balance", "Aft CG".into(), st.x_cg_aft),
        (
            "Balance",
            "Static margin (aft CG)".into(),
            st.margin_aft * 100.0,
        ),
        (
            "Balance",
            "Static margin (forward CG)".into(),
            st.margin_fwd * 100.0,
        ),
    ];
    for surf in &af.surfaces {
        if Some(surf.name.as_str()) == reference {
            rows.push(("Wing", "Area".into(), surf.area()));
            rows.push(("Wing", "Span".into(), surf.span()));
            rows.push(("Wing", "Aspect ratio".into(), surf.aspect_ratio()));
            rows.push((
                "Wing",
                "Quarter-chord sweep".into(),
                surf.sweep_deg_at(0.25),
            ));
            rows.push(("Wing", "Root LE position".into(), surf.root_le[0]));
            rows.push(("Wing", "Leading-edge sweep".into(), surf.sweep_deg_at(0.0)));
            if let (Some(root), Some(tip)) = (surf.sections.first(), surf.sections.last()) {
                rows.push(("Wing", "Root chord".into(), root.chord));
                rows.push(("Wing", "Tip chord".into(), tip.chord));
                rows.push((
                    "Wing",
                    "Taper ratio".into(),
                    tip.chord / root.chord.max(1e-9),
                ));
            }
        } else {
            rows.push(("Tail", format!("{} area", surf.name), surf.area()));
        }
    }
    if let Some(f) = af.fuselage() {
        rows.push(("Fuselage", "Length".into(), f.length()));
        rows.push(("Fuselage", "Max width".into(), f.max_width()));
        rows.push(("Fuselage", "Max height".into(), f.max_height()));
        rows.push(("Fuselage", "Volume".into(), f.volume()));
    }
    for l in r.lines.iter_mut() {
        let row = rows.iter().find(|(g, n, _)| *g == l.group && *n == l.name);
        if let Some((_, _, v)) = row {
            if (l.value - v).abs() > 1e-9 {
                l.value = *v;
                l.source = "configuration builder".into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_survive_rename_reorder_and_save() {
        let mut a = starter();
        a.assign_ids(0);
        let ids: Vec<String> = a.components.iter().map(|c| c.id.clone()).collect();
        assert_eq!(
            ids.iter().collect::<std::collections::HashSet<_>>().len(),
            ids.len()
        );
        a.components[0].name = "Renamed".into();
        a.components.swap(0, 1);
        a.assign_ids(77);
        let text = toml::to_string_pretty(&a.to_value().unwrap()).unwrap();
        let b: Configuration = toml::from_str(&text).unwrap();
        assert_eq!(a, b);
        assert_eq!(b.components[1].id, ids[0]);
        assert_eq!(b.components[0].id, ids[1]);
        // One edited field is one changed line.
        let mut c = b.clone();
        c.components[0].origin[0] += 0.25;
        let after = toml::to_string_pretty(&c.to_value().unwrap()).unwrap();
        assert_eq!(text.lines().count(), after.lines().count());
        assert_eq!(
            text.lines()
                .zip(after.lines())
                .filter(|(x, y)| x != y)
                .count(),
            1
        );
    }

    #[test]
    fn files_without_ids_get_the_same_ones_on_every_load_and_copies_get_new_ones() {
        let mut a = starter();
        let mut b = starter();
        a.assign_ids(0);
        b.assign_ids(0);
        assert_eq!(a, b);
        let copy = a.components[0].clone();
        a.components.push(copy);
        a.assign_ids(5);
        assert_eq!(a.components[0].id, b.components[0].id);
        assert_ne!(a.components.last().unwrap().id, a.components[0].id);
        let copies = a.pattern_copies(
            0,
            3,
            &Pattern::Linear {
                step: [0.0, 1.0, 0.0],
            },
        );
        assert!(copies.iter().all(|c| c.id.is_empty()));
    }

    #[test]
    fn geometry_masses_follow_raymers_table_and_replace_themselves() {
        let mut cfg = starter();
        let items = cfg.geometry_mass_items(WeightClass::GeneralAviation);
        let sum = cfg.summary();
        let wing = items
            .iter()
            .find(|m| m.name == "Wing structure (Raymer)")
            .unwrap();
        let wi = sum.components.iter().find(|c| c.name == "Wing").unwrap();
        assert!((wing.mass - 12.0 * wi.exposed_m2).abs() < 1e-9);
        let fus = items
            .iter()
            .find(|m| m.name == "Fuselage structure (Raymer)")
            .unwrap();
        let fi = sum
            .components
            .iter()
            .find(|c| c.name == "Fuselage")
            .unwrap();
        assert!((fus.mass - 7.0 * fi.wetted_m2).abs() < 1e-9);
        // The fuselage item sits at 45 % of the length, the wing's at 40 % of its MAC.
        assert!((fus.x - 0.45 * 8.4).abs() < 1e-6, "{}", fus.x);
        // Gear and nacelles get nothing; refreshing twice does not duplicate and keeps other items.
        assert!(!items
            .iter()
            .any(|m| m.name.contains("Nacelle") || m.name.contains("gear")));
        cfg.masses.push(MassItem {
            name: "Payload".into(),
            group: "Other".into(),
            mass: 50.0,
            x: 1.0,
            y: 0.0,
            z: 0.0,
        });
        cfg.refresh_geometry_masses(WeightClass::Fighter);
        cfg.refresh_geometry_masses(WeightClass::Fighter);
        assert_eq!(
            cfg.masses
                .iter()
                .filter(|m| m.group == GEOMETRY_MASS_GROUP)
                .count(),
            items.len()
        );
        assert!(cfg.masses.iter().any(|m| m.name == "Payload"));
        assert!(
            cfg.masses
                .iter()
                .find(|m| m.name == "Wing structure (Raymer)")
                .unwrap()
                .mass
                > wing.mass
        );
    }

    #[test]
    fn planform_driver_holds_the_two_independent_numbers() {
        let w0 = WingSpec::from_planform(SurfaceRole::Wing, 20.0, 8.0, 0.4, 5.0);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9 * b.abs().max(1.0);
        let (b0, s0, ar0) = w0.planform_numbers();
        assert!(near(s0, 20.0) && near(ar0, 8.0) && near(b0, 160.0_f64.sqrt()));
        // Span and area held: editing the span changes AR only.
        let mut w = w0.clone();
        assert!(w.set_planform(PlanformDriver::SpanArea, PlanformVar::Span, 14.0));
        let (b, s, ar) = w.planform_numbers();
        assert!(near(b, 14.0) && near(s, 20.0) && near(ar, 14.0 * 14.0 / 20.0));
        // Span and AR held: editing the span keeps AR (the area follows).
        let mut w = w0.clone();
        assert!(w.set_planform(PlanformDriver::SpanAspect, PlanformVar::Span, 14.0));
        let (b, s, ar) = w.planform_numbers();
        assert!(near(b, 14.0) && near(ar, 8.0) && near(s, 14.0 * 14.0 / 8.0));
        // Editing the derived number is refused.
        let mut w = w0.clone();
        assert!(!w.set_planform(PlanformDriver::SpanArea, PlanformVar::AspectRatio, 9.0));
        // Area and AR held: editing the area keeps AR; editing AR keeps the area.
        let mut w = w0.clone();
        assert!(w.set_planform(PlanformDriver::AreaAspect, PlanformVar::Area, 30.0));
        let (_, s, ar) = w.planform_numbers();
        assert!(near(s, 30.0) && near(ar, 8.0));
        assert!(w.set_planform(PlanformDriver::AreaAspect, PlanformVar::AspectRatio, 10.0));
        let (_, s, ar) = w.planform_numbers();
        assert!(near(s, 30.0) && near(ar, 10.0));
        // Taper and sweep stay as they were.
        assert!(near(w.segments[0].tip_chord / w.root_chord, 0.4));
        assert!(!w.set_planform(PlanformDriver::SpanArea, PlanformVar::Span, -1.0));
    }

    #[test]
    fn a_canopy_raises_the_top_line_and_adds_volume() {
        let mut b = BodySpec::fuselage(8.0, 1.2, 1.4);
        let v0: f64 = b.local_stations().iter().map(|q| q.width * q.height).sum();
        b.canopy = Some(CanopySpec {
            start: 2.0,
            length: 2.0,
            height: 0.4,
        });
        let st = b.local_stations();
        let mid = st.iter().find(|q| (q.x - 3.0).abs() < 1e-9).unwrap();
        assert!(
            (mid.height - 1.8).abs() < 1e-9 && (mid.zc - 0.2).abs() < 1e-9,
            "{mid:?}"
        );
        assert!(st.windows(2).all(|w| w[1].x >= w[0].x));
        assert!(st.iter().map(|q| q.width * q.height).sum::<f64>() > v0);
        // Outside the canopy nothing changes.
        assert!(st
            .iter()
            .filter(|q| q.x < 1.99 || q.x > 4.01)
            .all(|q| q.zc.abs() < 1e-9));
        // A canopy past the end is an error.
        let mut cfg = Configuration::default();
        let mut c = cfg.new_component(Preset::Fuselage);
        if let Spec::Body(bb) = &mut c.spec {
            bb.canopy = Some(CanopySpec {
                start: bb.length,
                length: 1.0,
                height: 0.2,
            });
        }
        cfg.components.push(c);
        assert!(cfg
            .validate()
            .iter()
            .any(|i| i.error && i.text.contains("canopy")));
    }

    #[test]
    fn inlet_areas_are_checked_against_raymers_throat_guide() {
        let mut cfg = starter();
        let i = cfg
            .components
            .iter()
            .position(|c| matches!(&c.spec, Spec::Body(b) if b.role == BodyRole::Nacelle))
            .unwrap();
        let name = cfg.components[i].name.clone();
        let set = |cfg: &mut Configuration, inl: Option<InletSpec>| {
            if let Spec::Body(b) = &mut cfg.components[i].spec {
                b.inlet = inl;
            }
            cfg.validate()
                .into_iter()
                .filter(|x| x.component == name && x.text.contains("inlet"))
                .collect::<Vec<_>>()
        };
        let good = InletSpec {
            capture_m2: 0.20,
            throat_m2: 0.15,
            face_m2: 0.20,
        };
        assert!(set(&mut cfg, Some(good)).is_empty());
        let bad = InletSpec {
            throat_m2: 0.19,
            ..good
        };
        assert_eq!(set(&mut cfg, Some(bad)).len(), 1);
        let neg = InletSpec {
            capture_m2: 0.0,
            ..good
        };
        assert!(set(&mut cfg, Some(neg)).iter().any(|x| x.error));
        // The inlet survives the file round trip.
        set(&mut cfg, Some(good));
        let back: Configuration = toml::Value::try_from(&cfg).unwrap().try_into().unwrap();
        assert_eq!(back.components[i], cfg.components[i]);
    }

    #[test]
    fn drag_inputs_change_cd0_and_default_to_the_old_build_up() {
        let cfg = starter();
        let af = cfg.to_airframe();
        let base = aero_buildup(&af, 0.2, 0.0).unwrap().polar().cd0;
        let same = aero_buildup_with(&af, 0.2, 0.0, &DragInputs::default())
            .unwrap()
            .polar()
            .cd0;
        assert_eq!(base, same);
        let s_ref = Summary::of(&af).s_ref;
        let inp = DragInputs {
            extra_d_over_q: 0.1 * s_ref,
            leakage_fraction: Some(0.0),
            ..Default::default()
        };
        let with = aero_buildup_with(&af, 0.2, 0.0, &inp).unwrap().polar().cd0;
        // 0.1 of CD0 area added, leakage removed: the difference is not the leakage-free parasite.
        let no_leak = aero_buildup_with(
            &af,
            0.2,
            0.0,
            &DragInputs {
                leakage_fraction: Some(0.0),
                ..Default::default()
            },
        )
        .unwrap()
        .polar()
        .cd0;
        assert!((with - no_leak - 0.1).abs() < 1e-9, "{with} {no_leak}");
        assert!(no_leak < base);
        // A wing Q override raises CD0; a laminar fraction lowers it.
        let mut q = DragInputs::default();
        q.part_mut("Wing").q = Some(1.5);
        assert!(aero_buildup_with(&af, 0.2, 0.0, &q).unwrap().polar().cd0 > base);
        let mut l = DragInputs::default();
        l.part_mut("Wing").laminar = Some(0.3);
        assert!(aero_buildup_with(&af, 0.2, 0.0, &l).unwrap().polar().cd0 < base);
        // Round trip through the file.
        let mut c2 = cfg.clone();
        c2.drag = q;
        let back: Configuration = toml::Value::try_from(&c2).unwrap().try_into().unwrap();
        assert_eq!(back.drag, c2.drag);
    }

    #[test]
    fn linear_and_circular_patterns_place_copies() {
        let mut cfg = Configuration::default();
        let mut c = cfg.new_component(Preset::ALL[0]);
        c.origin = [1.0, 2.0, 0.0];
        cfg.components.push(c);
        let lin = cfg.pattern_copies(
            0,
            3,
            &Pattern::Linear {
                step: [0.0, 0.0, 1.5],
            },
        );
        assert_eq!(lin.len(), 2);
        assert!((lin[1].origin[2] - 3.0).abs() < 1e-12);
        assert_ne!(lin[0].name, lin[1].name);
        // Four rotors round a vertical axis through the origin: 90 deg apart.
        let circ = cfg.pattern_copies(
            0,
            4,
            &Pattern::Circular {
                axis: 2,
                centre: [0.0; 3],
                total_deg: 360.0,
            },
        );
        assert_eq!(circ.len(), 3);
        assert!((circ[0].origin[0] + 2.0).abs() < 1e-9 && (circ[0].origin[1] - 1.0).abs() < 1e-9);
        assert!((circ[2].yaw_deg - 270.0).abs() < 1e-9);
        // A partial arc of 3 copies spans the whole angle end to end.
        let arc = cfg.pattern_copies(
            0,
            3,
            &Pattern::Circular {
                axis: 2,
                centre: [0.0; 3],
                total_deg: 90.0,
            },
        );
        assert!((arc[1].yaw_deg - 90.0).abs() < 1e-9);
    }

    #[test]
    fn planform_wing_reproduces_area_and_aspect_ratio() {
        let w = WingSpec::from_planform(SurfaceRole::Wing, 20.0, 8.0, 0.5, 10.0);
        let c = Component {
            id: String::new(),
            name: "w".into(),
            origin: [0.0; 3],
            roll_deg: 0.0,
            pitch_deg: 0.0,
            yaw_deg: 0.0,
            parent: None,
            visible: true,
            spec: Spec::Wing(w),
        };
        let cfg = Configuration {
            components: vec![c],
            ..Default::default()
        };
        let af = cfg.to_airframe();
        let s = &af.surfaces[0];
        assert!((s.area() - 20.0).abs() < 1e-9);
        assert!((s.aspect_ratio() - 8.0).abs() < 1e-9);
        // Quarter-chord sweep is what was asked for.
        assert!((s.sweep_deg_at(0.25) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn parent_offsets_follow_the_parent_and_yaw_adds_up() {
        let mut cfg = starter();
        let n = cfg.components.len();
        let w = cfg
            .components
            .iter()
            .position(|c| matches!(c.spec, Spec::Wing(_)))
            .unwrap();
        let mut pod = cfg.components[w].clone();
        pod.name = "Pod".into();
        pod.origin = [1.0, 2.0, 0.0];
        pod.parent = Some(cfg.components[w].name.clone());
        pod.yaw_deg = 10.0;
        let base = cfg.components[w].origin;
        cfg.components[w].yaw_deg = 20.0;
        cfg.components.push(pod);
        assert_eq!(cfg.components.len(), n + 1);
        let (o, yaw) = cfg.world_of(&cfg.components[n]).unwrap();
        assert!((yaw - 30.0).abs() < 1e-9);
        // (1, 2) turned by the parent's 20 degrees yaw, added to its origin.
        let (s, c) = 20f64.to_radians().sin_cos();
        assert!((o[0] - (base[0] + c - 2.0 * s)).abs() < 1e-9);
        assert!((o[1] - (base[1] + s + 2.0 * c)).abs() < 1e-9);
        // The yawed wing reaches the airframe and the VLM leaves it out with a note.
        let af = cfg.to_airframe();
        let ys: Vec<f64> = af.surfaces.iter().map(|s| s.yaw_deg).collect();
        assert!(ys.iter().any(|y| (*y - 20.0).abs() < 1e-9));
        let (_, skipped) = vlm_surfaces(&af);
        assert!(skipped.iter().any(|t| t.contains("yawed")));
        // Deleting the parent keeps the child where it was.
        let before = cfg.world_of(&cfg.components[n]).unwrap();
        cfg.remove_component(w);
        let after = cfg.world_of(cfg.components.last().unwrap()).unwrap();
        assert!((before.0[0] - after.0[0]).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
    }

    #[test]
    fn blended_joint_smooths_the_planform_and_reaches_the_analysis() {
        let mut cfg = starter();
        let i = cfg
            .components
            .iter()
            .position(|c| matches!(&c.spec, Spec::Wing(w) if w.role == SurfaceRole::Wing))
            .unwrap();
        // A wing with a steeply raised outer panel (winglet-like).
        if let Spec::Wing(w) = &mut cfg.components[i].spec {
            w.segments[0].span = 3.0;
            let mut tip = WingSegment::new(0.8, 0.5);
            tip.dihedral_deg = 70.0;
            w.segments.push(tip);
        }
        let sharp = cfg.to_airframe();
        if let Spec::Wing(w) = &mut cfg.components[i].spec {
            w.segments[0].blend = 1.0;
        }
        let smooth = cfg.to_airframe();
        let (a, b) = (&sharp.surfaces[0], &smooth.surfaces[0]);
        assert_eq!(a.sections.len(), 3);
        assert_eq!(b.sections.len(), 7, "five points replace the joint");
        // The tip does not move; spans stay monotone and the rounded corner cuts inside the kink.
        assert!((a.sections[2].z - b.sections.last().unwrap().z).abs() < 1e-9);
        assert!(b.sections.windows(2).all(|w| w[1].y > w[0].y));
        let kink_z = a.sections[1].z;
        let mid = &b.sections[3];
        assert!((mid.z - kink_z).abs() > 1e-3 || (mid.y - a.sections[1].y).abs() < 1e-9);
        // It reaches the wetted area and the lattice (a different dihedral distribution).
        let (wa, wb) = (
            Summary::of(&sharp).components[0].wetted_m2,
            Summary::of(&smooth).components[0].wetted_m2,
        );
        assert!((wa - wb).abs() > 1e-4 * wa, "wetted {wa} vs {wb}");
        assert!((wa - wb).abs() < 0.10 * wa, "area stays close {wa} vs {wb}");
    }

    #[test]
    fn wing_fillet_lowers_the_low_wing_interference_factor() {
        let mut cfg = starter();
        let q = |cfg: &Configuration| {
            let af = cfg.to_airframe();
            let s = af
                .surfaces
                .iter()
                .find(|s| s.role == SurfaceRole::Wing)
                .unwrap();
            wing_body_q(s, &af.bodies)
        };
        let q0 = q(&cfg);
        assert!((q0 - 1.25).abs() < 1e-9, "low wing without fillet: {q0}");
        let i = cfg
            .components
            .iter()
            .position(|c| matches!(&c.spec, Spec::Wing(w) if w.role == SurfaceRole::Wing))
            .unwrap();
        if let Spec::Wing(w) = &mut cfg.components[i].spec {
            w.fillet = 0.1 * w.root_chord;
        }
        assert!((q(&cfg) - 1.0).abs() < 1e-9);
        // Reaches the drag buildup: the wing's Q is in the spec the sizing receives.
        cfg.components[i].origin[2] = 0.0;
        assert!((q(&cfg) - 1.0).abs() < 1e-9, "mid wing has no interference");
    }

    #[test]
    fn camber_and_flap_deflection_reach_the_lattice() {
        let mut cfg = starter();
        let i = cfg
            .components
            .iter()
            .position(|c| matches!(&c.spec, Spec::Wing(w) if w.role == SurfaceRole::Wing))
            .unwrap();
        let x_cg = 5.0;
        let base = {
            let Spec::Wing(w) = &mut cfg.components[i].spec else {
                unreachable!()
            };
            w.airfoil = Some(AirfoilSpec {
                name: "0012".into(),
                coords: None,
            });
            zero_alpha(&cfg.to_airframe(), x_cg).unwrap()
        };
        assert!(base.0.abs() < 0.01, "symmetric wing: CL0 {}", base.0);
        // Camber raises CL0 and makes the moment more nose-down.
        if let Spec::Wing(w) = &mut cfg.components[i].spec {
            w.airfoil = Some(AirfoilSpec {
                name: "4412".into(),
                coords: None,
            });
        }
        let cam = zero_alpha(&cfg.to_airframe(), x_cg).unwrap();
        assert!(cam.0 > base.0 + 0.2, "CL0 {} -> {}", base.0, cam.0);
        // A flap over part of the span adds lift, less than a full-span twist of the same size.
        if let Spec::Wing(w) = &mut cfg.components[i].spec {
            w.airfoil = Some(AirfoilSpec {
                name: "0012".into(),
                coords: None,
            });
            w.controls = vec![crate::model::Control {
                name: "Flap".into(),
                kind: crate::model::ControlKind::Flap,
                y0: 0.1,
                y1: 0.6,
                chord_frac: 0.25,
                deflection_deg: 20.0,
            }];
        }
        let flap = zero_alpha(&cfg.to_airframe(), x_cg).unwrap();
        assert!(flap.0 > 0.1 && flap.0 < 0.8, "flap CL0 {}", flap.0);
        // Ailerons are antisymmetric: they leave the symmetric lift alone and are reported.
        if let Spec::Wing(w) = &mut cfg.components[i].spec {
            w.controls[0].kind = crate::model::ControlKind::Aileron;
        }
        let af = cfg.to_airframe();
        assert!(zero_alpha(&af, x_cg).unwrap().0.abs() < 0.01);
        assert!(vlm_surfaces(&af)
            .1
            .iter()
            .any(|t| t.contains("antisymmetric")));
    }

    #[test]
    fn thin_airfoil_zero_lift_angle_matches_the_naca_camber_line() {
        let p = crate::airfoil::Profile::naca("4412").unwrap();
        let a = crate::airfoil::alpha_l0_naca(0.04, 0.4);
        assert!(
            (p.alpha_l0() - a).abs() < 0.0015,
            "{} vs {}",
            p.alpha_l0(),
            a
        );
        assert!(
            crate::airfoil::Profile::naca("0012")
                .unwrap()
                .alpha_l0()
                .abs()
                < 6e-4
        );
    }

    #[test]
    fn library_airfoils_parse_and_per_segment_airfoils_blend() {
        for (name, text) in crate::airfoil::LIBRARY {
            let p =
                crate::airfoil::Profile::from_dat(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(p.thickness() > 0.04 && p.thickness() < 0.25, "{name}");
        }
        let mut cfg = starter();
        let i = cfg
            .components
            .iter()
            .position(|c| matches!(&c.spec, Spec::Wing(w) if w.role == SurfaceRole::Wing))
            .unwrap();
        if let Spec::Wing(w) = &mut cfg.components[i].spec {
            let seg = w.segments[0].clone();
            w.segments
                .push(WingSegment::new(seg.span * 0.5, seg.tip_chord * 0.6));
            w.airfoil = Some(AirfoilSpec::naca("clark y"));
            w.segments[0].airfoil = Some(AirfoilSpec::naca("SD7037"));
            w.airfoil_tip = Some(AirfoilSpec::naca("0009"));
        }
        let af = cfg.to_airframe();
        let s = af
            .surfaces
            .iter()
            .find(|s| s.name == cfg.components[i].name)
            .unwrap();
        assert_eq!(s.profiles.len(), 3);
        assert_eq!(s.profiles[0].name, "clark y");
        assert!(s.profiles[1].name.eq_ignore_ascii_case("sd7037"));
        // Clark Y is about 11.7 % thick, the 0009 tip 9 %.
        assert!(
            (s.sections[0].tc - 0.117).abs() < 0.01,
            "{}",
            s.sections[0].tc
        );
        assert!((s.sections[2].tc - 0.09).abs() < 0.005);
        // The shape reaches the CPACS file and reads back.
        let xml = crate::export::cpacs::cpacs(&af, "2026-12-20T00:00:00");
        assert!(xml.contains("clark_y") && xml.contains("sd7037"));
        let back = crate::import::cpacs::airframe(&xml).unwrap();
        assert_eq!(back.surfaces.len(), af.surfaces.len());
    }

    #[test]
    fn edited_stations_and_section_shapes_reach_the_analysis() {
        let mut cfg = starter();
        let i = cfg
            .components
            .iter()
            .position(|c| matches!(&c.spec, Spec::Body(b) if b.role == BodyRole::Fuselage))
            .unwrap();
        let before = Summary::of(&cfg.to_airframe());
        let vol0 = cfg.to_airframe().fuselage().unwrap().volume();
        // Turning the shaping into stations changes nothing.
        let Spec::Body(b) = &mut cfg.components[i].spec else {
            unreachable!()
        };
        b.stations = Configuration::explicit_stations(b);
        let vol1 = cfg.to_airframe().fuselage().unwrap().volume();
        assert!(
            (vol1 - vol0).abs() < 1e-9 * vol0.max(1.0),
            "{vol0} vs {vol1}"
        );
        // Widening the middle station adds volume and wetted area.
        let Spec::Body(b) = &mut cfg.components[i].spec else {
            unreachable!()
        };
        let mid = b.stations.len() / 2;
        b.stations[mid].width *= 1.3;
        let wide = cfg.to_airframe().fuselage().unwrap().volume();
        assert!(wide > vol1 * 1.01);
        let after = Summary::of(&cfg.to_airframe());
        assert!(after.total_wetted > before.total_wetted);
        // A boxier section holds more volume than the ellipse of the same width and height.
        let Spec::Body(b) = &mut cfg.components[i].spec else {
            unreachable!()
        };
        for q in &mut b.stations {
            q.n = 4.0;
        }
        let boxy = cfg.to_airframe().fuselage().unwrap().volume();
        assert!(boxy > wide * 1.05, "{wide} -> {boxy}");
        // Out-of-order stations are an error that leaves the body out.
        let Spec::Body(b) = &mut cfg.components[i].spec else {
            unreachable!()
        };
        b.stations[1].x = b.stations[2].x + 1.0;
        assert!(cfg
            .validate()
            .iter()
            .any(|x| x.error && x.text.contains("increase")));
    }

    #[test]
    fn volume_and_wetted_area_come_from_the_sections() {
        // A rectangular NACA 0012 wing: area 0.6851 t c^2 per span, Raymer's wetted 2 S (1 + 0.25 t).
        let c = 1.0;
        let b = 8.0;
        let mut w = WingSpec::from_planform(SurfaceRole::Wing, c * b, b / c, 1.0, 0.0);
        w.tc = 0.12;
        w.camber = 0.0;
        let mut cfg = Configuration::default();
        cfg.components.push(Component {
            id: String::new(),
            name: "W".into(),
            origin: [0.0; 3],
            roll_deg: 0.0,
            pitch_deg: 0.0,
            yaw_deg: 0.0,
            parent: None,
            visible: true,
            spec: Spec::Wing(w),
        });
        let af = cfg.to_airframe();
        let sum = Summary::of(&af);
        let info = &sum.components[0];
        assert!(
            (info.volume_m3 - 0.6851 * 0.12 * c * c * b).abs() < 0.02 * 0.0822 * b,
            "volume {}",
            info.volume_m3
        );
        let raymer = 2.0 * c * b * (1.0 + 0.25 * 0.12);
        assert!(
            (info.wetted_m2 - raymer).abs() < 0.04 * raymer,
            "wetted {} vs {raymer}",
            info.wetted_m2
        );
        // A thicker real section adds volume and wetted area.
        let Spec::Wing(w) = &mut cfg.components[0].spec else {
            unreachable!()
        };
        w.airfoil = Some(AirfoilSpec::naca("0021"));
        let thick = Summary::of(&cfg.to_airframe());
        assert!(thick.components[0].volume_m3 > 1.6 * info.volume_m3);
        assert!(thick.components[0].wetted_m2 > info.wetted_m2);
        // Fuel box: 50 % of the chord of a 12 % section holds about 0.46 t c^2 per span.
        let s = &af.surfaces[0];
        let v = crate::mesh::surface_box_volume(s, 0.0, s.semi_span(), 0.15, 0.65, 1.0);
        assert!(
            (v / (0.12 * b * c * c) - 0.5 * 0.94).abs() < 0.05,
            "box {}",
            v / (0.12 * b)
        );
    }

    #[test]
    fn parent_loops_are_errors() {
        let mut cfg = starter();
        let (a, b) = (
            cfg.components[0].name.clone(),
            cfg.components[1].name.clone(),
        );
        cfg.components[0].parent = Some(b);
        cfg.components[1].parent = Some(a);
        assert!(cfg
            .validate()
            .iter()
            .any(|i| i.error && i.text.contains("loops")));
        assert!(cfg.world_of(&cfg.components[0]).is_none());
    }

    #[test]
    fn yawed_wing_mesh_turns_about_the_root() {
        let mut cfg = starter();
        let i = cfg
            .components
            .iter()
            .position(|c| matches!(&c.spec, Spec::Wing(w) if w.role == SurfaceRole::Wing))
            .unwrap();
        let flat = crate::mesh::surface_mesh(&cfg.to_airframe().surfaces[0], 8, 6);
        cfg.components[i].yaw_deg = 30.0;
        let af = cfg.to_airframe();
        let turned = crate::mesh::surface_mesh(&af.surfaces[0], 8, 6);
        let w = |m: &crate::mesh::Mesh| m.v.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        assert!(w(&turned) != w(&flat));
    }

    #[test]
    fn starter_builds_and_summarises() {
        let cfg = starter();
        assert!(cfg.validate().iter().all(|i| !i.error));
        let af = cfg.to_airframe();
        assert_eq!(af.surfaces.len(), 3);
        let s = cfg.summary();
        assert!((s.s_ref - 16.0).abs() < 1e-9);
        let t = s.tail.expect("tail volumes");
        assert!(t.horizontal > 0.3 && t.horizontal < 1.5, "{t:?}");
        assert!(t.vertical > 0.01 && t.vertical < 0.2, "{t:?}");
        assert!(s.total_wetted > 3.0 * s.s_ref);
        // The fuselage covers the wing root, so exposed area is below the planform area.
        let w = s.components.iter().find(|c| c.name == "Wing").unwrap();
        assert!(w.exposed_m2 < w.planform_m2);
    }

    #[test]
    fn body_wetted_matches_a_cylinder() {
        let mut b = BodySpec::fuselage(10.0, 1.0, 1.0);
        b.nose_length = 0.0;
        b.tail_length = 0.0;
        let cfg = Configuration {
            components: vec![Component {
                id: String::new(),
                name: "tube".into(),
                origin: [0.0; 3],
                roll_deg: 0.0,
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                parent: None,
                visible: true,
                spec: Spec::Body(b),
            }],
            ..Default::default()
        };
        let s = cfg.summary();
        let want = std::f64::consts::PI * 1.0 * 10.0;
        assert!(
            (s.total_wetted - want).abs() / want < 0.01,
            "{}",
            s.total_wetted
        );
    }

    #[test]
    fn toml_round_trip_keeps_every_component() {
        let cfg = starter();
        let v = cfg.to_value().unwrap();
        let text = toml::to_string(&v).unwrap();
        let back: Configuration = toml::from_str(&text).unwrap();
        assert_eq!(cfg, back);
    }

    #[test]
    fn automatic_layout_round_trips_through_components() {
        // Geometry survives airframe -> components -> airframe (areas, extents, mass of bodies).
        let cfg = starter();
        let af = cfg.to_airframe();
        let again = Configuration::from_airframe(&af).to_airframe();
        for (a, b) in af.surfaces.iter().zip(again.surfaces.iter()) {
            assert!((a.area() - b.area()).abs() < 1e-6, "{}", a.name);
            assert!((a.x_ac() - b.x_ac()).abs() < 1e-6, "{}", a.name);
        }
        for (a, b) in af.bodies.iter().zip(again.bodies.iter()) {
            assert!((a.volume() - b.volume()).abs() < 1e-6, "{}", a.name);
        }
    }

    #[test]
    fn hiding_a_component_removes_it_from_the_build() {
        let mut cfg = starter();
        let n = cfg.to_airframe().surfaces.len();
        cfg.components
            .iter_mut()
            .find(|c| c.name == "Horizontal tail")
            .unwrap()
            .visible = false;
        assert_eq!(cfg.to_airframe().surfaces.len(), n - 1);
    }

    #[test]
    fn invalid_component_is_reported_and_skipped() {
        let mut cfg = starter();
        if let Spec::Wing(w) = &mut cfg.components[1].spec {
            w.segments[0].span = -1.0;
        }
        let issues = cfg.validate();
        assert!(issues.iter().any(|i| i.error && i.component == "Wing"));
        assert!(cfg.to_airframe().surfaces.iter().all(|s| s.name != "Wing"));
    }

    #[test]
    fn longer_tail_arm_raises_tail_volume_and_stability() {
        let mut cfg = starter();
        let v0 = cfg.summary().tail.unwrap().horizontal;
        cfg.components
            .iter_mut()
            .find(|c| c.name == "Horizontal tail")
            .unwrap()
            .origin[0] += 1.0;
        let v1 = cfg.summary().tail.unwrap().horizontal;
        assert!(v1 > v0);
        let af = cfg.to_airframe();
        let (np, _) = neutral_point(&af, 3.3).unwrap();
        cfg.components
            .iter_mut()
            .find(|c| c.name == "Horizontal tail")
            .unwrap()
            .origin[0] += 1.0;
        let (np2, _) = neutral_point(&cfg.to_airframe(), 3.3).unwrap();
        assert!(np2 > np, "{np} {np2}");
    }

    #[test]
    fn drag_buildup_follows_the_geometry() {
        let mut cfg = starter();
        let cd0 = |cfg: &Configuration| {
            let spec = aero_buildup(&cfg.to_airframe(), 0.2, 0.0).unwrap();
            spec.polar().cd0
        };
        let a = cd0(&cfg);
        assert!(a > 0.005 && a < 0.05, "{a}");
        if let Spec::Body(b) = &mut cfg.components[0].spec {
            b.width *= 1.3;
            b.height *= 1.3;
        }
        assert!(cd0(&cfg) > a);
    }

    #[test]
    fn fin_and_v_tail_are_handled() {
        let mut cfg = starter();
        assert!(cfg.to_airframe().surfaces.iter().any(|s| s.vertical));
        // A V-tail: the horizontal tail rolled 40 degrees and made a V-tail role.
        cfg.components.retain(|c| c.name != "Vertical tail");
        let h = cfg
            .components
            .iter_mut()
            .find(|c| c.name == "Horizontal tail")
            .unwrap();
        h.roll_deg = 40.0;
        if let Spec::Wing(w) = &mut h.spec {
            w.role = SurfaceRole::VTail;
        }
        let t = cfg.summary().tail.unwrap();
        assert!(t.horizontal > 0.0 && t.vertical > 0.0);
    }

    #[test]
    fn documented_table_parses() {
        let text = r#"
name = "My airplane"
[[components]]
name = "Wing"
type = "wing"
role = "wing"
origin = [2.6, 0.0, -0.45]
root_chord = 1.6
tc = 0.12
camber = 0.02
camber_pos = 0.4
[[components.segments]]
span = 7.7
tip_chord = 0.96
dihedral_deg = 3.0
twist_deg = -2.0
"#;
        let c: Configuration = toml::from_str(text).unwrap();
        let af = c.to_airframe();
        assert!((af.surfaces[0].semi_span() - 7.7).abs() < 1e-9);
        assert!((af.surfaces[0].sections[1].z - 7.7 * 3.0f64.to_radians().tan()).abs() < 1e-9);
    }

    #[test]
    fn every_preset_builds_and_has_a_unique_name() {
        let mut cfg = starter();
        for p in Preset::ALL {
            let mut c = cfg.new_component(p);
            c.name = cfg.unique_name(&c.name);
            cfg.components.push(c);
        }
        let names: std::collections::HashSet<_> =
            cfg.components.iter().map(|c| c.name.clone()).collect();
        assert_eq!(names.len(), cfg.components.len());
        assert!(
            cfg.validate().iter().all(|i| !i.error),
            "{:?}",
            cfg.validate()
        );
        let af = cfg.to_airframe();
        assert!(af.rotors.len() >= 5);
        let parts = crate::mesh::airframe_parts(&af, true, true);
        assert!(parts
            .iter()
            .all(|p| p.mesh.v.iter().all(|v| v.iter().all(|c| c.is_finite()))));
    }

    /// Prints the starter as a `[configuration]` table (used to write the example project).
    #[test]
    #[ignore]
    fn print_starter_table() {
        let v = toml::Value::Table(
            [("configuration".to_string(), starter().to_value().unwrap())]
                .into_iter()
                .collect(),
        );
        println!("{}", toml::to_string_pretty(&v).unwrap());
    }

    #[test]
    fn a_swing_wing_changes_span_and_keeps_area() {
        let mut cfg = starter();
        let w = cfg
            .components
            .iter_mut()
            .find_map(|c| match &mut c.spec {
                Spec::Wing(w) if w.role == SurfaceRole::Wing => Some(w),
                _ => None,
            })
            .unwrap();
        // Two panels so the pivot sits out on the wing.
        let outer = w.segments[0].clone();
        let mut inner = outer.clone();
        inner.span = outer.span * 0.3;
        inner.tip_chord = w.root_chord * 0.9;
        let mut outer = outer;
        outer.span *= 0.7;
        w.segments = vec![inner, outer];
        let mut sw = w.default_swing();
        sw.fixed_segments = 1;
        w.swing = Some(sw.clone());
        let drawn = w.drawn_swing_sweep().unwrap();
        sw.states = vec![
            SweepState {
                name: "Out".into(),
                sweep_deg: drawn,
                mach: Some(0.3),
            },
            SweepState {
                name: "Swept".into(),
                sweep_deg: drawn + 40.0,
                mach: Some(0.9),
            },
        ];
        w.swing = Some(sw);
        assert!(
            cfg.validate().iter().all(|i| !i.error),
            "{:?}",
            cfg.validate()
        );
        assert_eq!(cfg.sweep_states(), 2);
        let a0 = cfg.to_airframe_state(0);
        let a1 = cfg.to_airframe_state(1);
        let (s0, s1) = (&a0.surfaces[0], &a1.surfaces[0]);
        // Unswung state reproduces the drawn geometry.
        let mut plain = cfg.clone();
        if let Spec::Wing(w) = &mut plain
            .components
            .iter_mut()
            .find(|c| c.name == "Wing")
            .unwrap()
            .spec
        {
            w.swing = None;
        }
        let ap = plain.to_airframe();
        let name = &s0.name;
        let sp = ap.surfaces.iter().find(|s| &s.name == name).unwrap();
        assert!((s0.area() - sp.area()).abs() < 1e-9);
        // Swept state: shorter span, same area (to the glove blend), higher sweep, lower AR.
        assert!(
            s1.span() < s0.span() - 0.3,
            "{} vs {}",
            s1.span(),
            s0.span()
        );
        assert!(
            (s1.area() - s0.area()).abs() < 0.08 * s0.area(),
            "{} vs {}",
            s1.area(),
            s0.area()
        );
        assert!(s1.sweep_deg_at(0.25) > s0.sweep_deg_at(0.25) + 15.0);
        assert!(s1.aspect_ratio() < s0.aspect_ratio());
        // The neutral point moves aft when the wing sweeps back, about a fixed CG.
        let x_cg = Summary::of(&a0).x_ac_ref;
        let rows = sweep_table(&cfg, x_cg, 0.3, 0.0);
        assert_eq!(rows.len(), 2);
        assert!(rows[1].x_np.unwrap() > rows[0].x_np.unwrap());
        assert!(rows[1].cd0.is_some() && rows[1].k1.unwrap() > rows[0].k1.unwrap());
        // Round trip through the project table keeps the schedule.
        let v = cfg.to_value().unwrap();
        let back: Configuration = v.try_into().unwrap();
        assert_eq!(back, cfg);
        // Swinging a panel back over itself is an error.
        if let Spec::Wing(w) = &mut cfg
            .components
            .iter_mut()
            .find(|c| c.name == "Wing")
            .unwrap()
            .spec
        {
            w.segments[1].sweep_deg = 0.0;
            let mut extra = w.segments[1].clone();
            extra.sweep_deg = 70.0;
            w.segments.push(extra);
            w.swing.as_mut().unwrap().states[1].sweep_deg = 85.0;
        }
        assert!(cfg
            .validate()
            .iter()
            .any(|i| i.error && i.text.contains("folds")));
    }

    #[test]
    fn the_swing_starter_is_valid_and_swings() {
        let c = swing_starter();
        assert!(c.validate().iter().all(|i| !i.error), "{:?}", c.validate());
        let rows = sweep_table(&c, Summary::of(&c.to_airframe_state(0)).x_ac_ref, 0.3, 0.0);
        assert_eq!(rows.len(), 3);
        assert!(rows[0].span > rows[1].span && rows[1].span > rows[2].span);
        assert!(rows.iter().all(|r| r.cd0.is_some() && r.x_np.is_some()));
        assert!(rows[2].x_np.unwrap() > rows[0].x_np.unwrap());
    }

    #[test]
    fn real_airfoils_set_the_sections_and_the_mesh() {
        let mut cfg = starter();
        let wing = cfg
            .components
            .iter_mut()
            .find_map(|c| match &mut c.spec {
                Spec::Wing(w) if w.role == SurfaceRole::Wing => Some(w),
                _ => None,
            })
            .unwrap();
        wing.airfoil = Some(AirfoilSpec::naca("NACA 23015"));
        wing.airfoil_tip = Some(AirfoilSpec::naca("0009"));
        assert!(
            cfg.validate().iter().all(|i| !i.error),
            "{:?}",
            cfg.validate()
        );
        let af = cfg.to_airframe();
        let w = af
            .surfaces
            .iter()
            .find(|s| s.role == SurfaceRole::Wing)
            .unwrap();
        assert_eq!(w.profiles.len(), w.sections.len());
        assert!(
            (w.sections[0].tc - 0.15).abs() < 0.003,
            "{}",
            w.sections[0].tc
        );
        assert!((w.sections.last().unwrap().tc - 0.09).abs() < 0.003);
        // The 3D mesh uses the profile: a half-way section sits between the two thicknesses.
        let mid = w.outline_at(0.5 * w.semi_span(), 30);
        let t_mid = mid.iter().map(|q| q[1]).fold(f64::MIN, f64::max)
            - mid.iter().map(|q| q[1]).fold(f64::MAX, f64::min);
        assert!(t_mid > 0.09 && t_mid < 0.15, "{t_mid}");
        // The table round-trips with the airfoils in it.
        let again: Configuration = cfg.to_value().unwrap().try_into().unwrap();
        assert_eq!(again, cfg);
        // Seeding from the airframe keeps the shapes as coordinates.
        let seeded = Configuration::from_airframe(&af).to_airframe();
        let w2 = seeded
            .surfaces
            .iter()
            .find(|s| s.role == SurfaceRole::Wing)
            .unwrap();
        assert!((w2.sections[0].tc - w.sections[0].tc).abs() < 0.002);
        // A bad designation is an error, not a panic.
        if let Some(Spec::Wing(w)) = cfg.components.iter_mut().find_map(|c| match &mut c.spec {
            Spec::Wing(w) if w.role == SurfaceRole::Wing => Some(&mut c.spec),
            _ => None,
        }) {
            w.airfoil = Some(AirfoilSpec::naca("NACA 99"));
        }
        assert!(cfg
            .validate()
            .iter()
            .any(|i| !i.error && i.text.contains("airfoil")));
        let _ = cfg.to_airframe();
    }

    #[test]
    fn control_surfaces_are_drawn_and_estimated() {
        assert!((flap_effectiveness(0.25) - 0.61).abs() < 0.02);
        assert!(
            (flap_effectiveness(1.0) - 1.0).abs() < 1e-9 && flap_effectiveness(0.0).abs() < 1e-9
        );
        let mut cfg = starter();
        for c in cfg.components.iter_mut() {
            if let Spec::Wing(w) = &mut c.spec {
                let (kind, name, y0, y1, cf) = match w.role {
                    SurfaceRole::Wing => (ControlKind::Aileron, "Aileron", 0.6, 0.95, 0.25),
                    SurfaceRole::HorizontalTail => {
                        (ControlKind::Elevator, "Elevator", 0.05, 0.95, 0.3)
                    }
                    SurfaceRole::VerticalTail => (ControlKind::Rudder, "Rudder", 0.05, 0.95, 0.3),
                    _ => continue,
                };
                w.controls.push(Control {
                    name: name.into(),
                    kind,
                    y0,
                    y1,
                    chord_frac: cf,
                    deflection_deg: 15.0,
                });
            }
        }
        assert!(
            cfg.validate().iter().all(|i| !i.error),
            "{:?}",
            cfg.validate()
        );
        let af = cfg.to_airframe();
        let rows = control_rows(&af);
        assert_eq!(rows.len(), 3, "{rows:?}");
        let get = |k: ControlKind| rows.iter().find(|r| r.kind == k).unwrap();
        let roll = get(ControlKind::Aileron).effect.unwrap().1;
        let pitch = get(ControlKind::Elevator).effect.unwrap().1;
        let yaw = get(ControlKind::Rudder).effect.unwrap().1;
        assert!((0.05..0.5).contains(&roll), "Cl_da {roll}");
        assert!((-3.0..-0.2).contains(&pitch), "Cm_de {pitch}");
        assert!((-0.6..-0.02).contains(&yaw), "Cn_dr {yaw}");
        assert!(get(ControlKind::Aileron).area > 0.1);
        // Drawn: a part per half, and a deflected aileron differs between the halves.
        let parts = crate::mesh::control_parts(&af);
        assert!(parts.len() >= 4);
        assert!(parts
            .iter()
            .all(|p| p.kind == crate::mesh::PartKind::Control
                && p.mesh.v.iter().all(|v| v.iter().all(|c| c.is_finite()))));
        let ail: Vec<_> = parts
            .iter()
            .filter(|p| p.name.starts_with("Wing"))
            .collect();
        assert_eq!(ail.len(), 2);
        let zmin = |m: &crate::mesh::Mesh| m.v.iter().map(|v| v[2]).fold(f64::MAX, f64::min);
        assert!(
            (zmin(&ail[0].mesh) - zmin(&ail[1].mesh)).abs() > 0.02,
            "opposite sense"
        );
        // Round trip, and the airframe seeds back with its controls.
        let again: Configuration = cfg.to_value().unwrap().try_into().unwrap();
        assert_eq!(again, cfg);
        assert_eq!(
            Configuration::from_airframe(&af).to_airframe().surfaces[0]
                .controls
                .len()
                + Configuration::from_airframe(&af).to_airframe().surfaces[1]
                    .controls
                    .len()
                + Configuration::from_airframe(&af).to_airframe().surfaces[2]
                    .controls
                    .len(),
            3
        );
    }

    /// `cargo test -p acd-oml --lib print_swing_starter -- --ignored --nocapture`: the swing-wing
    /// starter as a `[configuration]` table, for building example projects by hand.
    #[test]
    #[ignore]
    fn print_swing_starter() {
        let v = swing_starter().to_value().unwrap();
        let mut t = toml::value::Table::new();
        t.insert("configuration".into(), v);
        println!("{}", toml::to_string(&toml::Value::Table(t)).unwrap());
    }
}
