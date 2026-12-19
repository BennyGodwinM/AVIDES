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
use acd_core::aero_buildup::{
    wing_wetted_area, AeroBuildupSpec, DragBuildup, DragComponent, Shape,
};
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
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WingSpec {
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
            segments: vec![seg],
        }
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
            segments: vec![seg],
        }
    }
    /// Total semi-span (m): the sum of the segments.
    pub fn semi_span(&self) -> f64 {
        self.segments.iter().map(|s| s.span).sum()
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
        }
    }
    /// The body's stations with x measured from its own nose.
    pub fn local_stations(&self) -> Vec<BodySection> {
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
    /// Hidden components are kept in the file but left out of the build.
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(flatten)]
    pub spec: Spec,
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
            match &c.spec {
                Spec::Wing(w) => {
                    if w.segments.is_empty() {
                        err(&c.name, "needs at least one segment".into(), true);
                    }
                    if !(w.root_chord > 0.0) {
                        err(&c.name, "root chord must be positive".into(), true);
                    }
                    if !(0.02..=0.6).contains(&w.tc) {
                        err(
                            &c.name,
                            "thickness ratio should be 0.02 to 0.6".into(),
                            true,
                        );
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

    fn surface_of(c: &Component, w: &WingSpec) -> Surface {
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
        Surface {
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

    /// Build the airframe. Hidden components and components with errors are left out.
    pub fn to_airframe(&self) -> Airframe {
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
        for c in self
            .components
            .iter()
            .filter(|c| c.visible && !bad.contains(&c.name))
        {
            match &c.spec {
                Spec::Wing(w) => af.surfaces.push(Self::surface_of(c, w)),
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
                    let v = |deg: f64| [deg.to_radians().cos(), 0.0, deg.to_radians().sin()];
                    let mk = |name: String, hub: V3| Rotor {
                        name,
                        kind: r.kind,
                        hub,
                        radius: r.radius,
                        blades: r.blades,
                        axis_hover: v(r.axis_hover_deg + c.pitch_deg),
                        axis_cruise: v(r.axis_cruise_deg + c.pitch_deg),
                        tilt_deg: r.tilt_deg,
                        pivot: None,
                        tilt_axis: None,
                        tilt_range_deg: None,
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
            let r = &sec[0];
            components.push(Component {
                name: s.name.clone(),
                origin: [s.root_le[0], s.root_le[1], s.root_le[2] + r.z],
                roll_deg: if s.vertical { 90.0 } else { s.cant_deg },
                pitch_deg: s.incidence_deg,
                visible: true,
                spec: Spec::Wing(WingSpec {
                    role: s.role,
                    symmetric: s.symmetric,
                    root_chord: r.chord,
                    tc: r.tc,
                    camber: r.camber,
                    camber_pos: r.camber_pos,
                    root_twist_deg: r.twist,
                    segments: segs,
                }),
            });
        }
        for b in &af.bodies {
            let x0 = b.x_start();
            components.push(Component {
                name: b.name.clone(),
                origin: [x0, b.y, 0.0],
                roll_deg: 0.0,
                pitch_deg: 0.0,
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
                name: r.name.clone(),
                origin: r.hub,
                roll_deg: 0.0,
                pitch_deg: 0.0,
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
                }),
            });
        }
        for g in &af.gear {
            components.push(Component {
                name: g.name.clone(),
                origin: g.attach,
                roll_deg: 0.0,
                pitch_deg: 0.0,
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
        }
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
            let a = &s.sections[0];
            let t = s.sections.last().unwrap();
            let tc_root = s.interp(cut, |q| q.tc);
            let taper = t.chord / a.chord.max(1e-9);
            let tau = t.tc / tc_root.max(1e-9);
            // Eqs. 7.11 and 7.12 take the exposed planform area of the whole surface.
            let wet = wing_wetted_area(exposed, tc_root, taper, tau);
            let vol = {
                // Thickness integral: 0.68 * tc * c^2 per unit span (NACA 4-digit area 0.685 tc c^2).
                let mut v = 0.0;
                for w in s.sections.windows(2) {
                    let n = 12;
                    for i in 0..n {
                        let y = w[0].y + (i as f64 + 0.5) / n as f64 * (w[1].y - w[0].y);
                        let c = s.chord_at(y);
                        v += 0.685 * s.interp(y, |q| q.tc) * c * c * (w[1].y - w[0].y) / n as f64;
                    }
                }
                v * sides
            };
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
        if s.vertical && s.root_le[1].abs() > 1e-6 {
            skipped.push(format!("{} (vertical surface off the centre line)", s.name));
            continue;
        }
        let secs: Vec<acd_vlm::Section> = s
            .sections
            .iter()
            .map(|q| {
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
                    twist_deg: q.twist + s.incidence_deg,
                }
            })
            .collect();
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

/// Neutral point (x, m) and static margin (fraction of the reference MAC) about `x_cg` from the
/// vortex-lattice solver. `None` when the configuration has no reference wing or the solver fails.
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
    acd_vlm::stability(&surfs, &cond)
        .ok()
        .map(|s| (s.x_np, s.static_margin))
}

/// Lift slope, pitch stiffness (per radian, about `x_cg`) and, when the solver can, the sideslip
/// derivatives `Cn_beta` and `Cl_beta` (per radian). Lifting surfaces only: no fuselage effect.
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
        st.cm_alpha,
        lat.as_ref().map(|l| l.cn_beta),
        lat.as_ref().map(|l| l.cl_beta),
    ))
}

/// Component drag buildup of the built airframe in the project's `[aero_buildup]` form (wetted
/// areas as ratios to the reference wing area). Interference factors are typical values (Raymer
/// Table 12.6 range: tails 1.03 to 1.08, nacelles 1.3 or more); gear and stores add through
/// `misc_d_over_q` which this does not set.
pub fn aero_buildup(af: &Airframe, mach: f64, altitude_m: f64) -> Option<AeroBuildupSpec> {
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
            SurfaceRole::Wing => 1.0,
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
    Some(AeroBuildupSpec {
        buildup: DragBuildup {
            components,
            misc_d_over_q: 0.0,
            leakage_fraction: 0.03,
            roughness: None,
        },
        mach,
        altitude_m,
        aspect_ratio: sum.aspect_ratio,
        le_sweep_deg: reference.sweep_deg_at(0.0),
    })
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
    let r = &mut d.report;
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
    for i in c.validate() {
        r.notes.push(format!(
            "Configuration {}{}: {}",
            if i.error { "error in " } else { "" },
            i.component,
            i.text
        ));
    }
    r.notes.push(
        "Geometry comes from the configuration builder; masses, fuel volume, gear and area-rule checks still come from the automatic layout."
            .into(),
    );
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
            name,
            origin,
            roll_deg: 0.0,
            pitch_deg: 0.0,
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
pub fn starter() -> Configuration {
    let mut wing = WingSpec::from_planform(SurfaceRole::Wing, 16.0, 7.5, 0.6, 0.0);
    wing.tc = 0.12;
    wing.camber = 0.02;
    wing.camber_pos = 0.4;
    let mut ht = WingSpec::from_planform(SurfaceRole::HorizontalTail, 3.0, 4.5, 0.6, 5.0);
    ht.tc = 0.09;
    let vt = WingSpec::fin(1.3, 1.5, 0.8, 35.0);
    let c = |name: &str, origin: V3, spec: Spec| Component {
        name: name.into(),
        origin,
        roll_deg: 0.0,
        pitch_deg: 0.0,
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planform_wing_reproduces_area_and_aspect_ratio() {
        let w = WingSpec::from_planform(SurfaceRole::Wing, 20.0, 8.0, 0.5, 10.0);
        let c = Component {
            name: "w".into(),
            origin: [0.0; 3],
            roll_deg: 0.0,
            pitch_deg: 0.0,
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
                name: "tube".into(),
                origin: [0.0; 3],
                roll_deg: 0.0,
                pitch_deg: 0.0,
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
}
