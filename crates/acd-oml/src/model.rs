//! Geometry and layout data model.
//!
//! One general airframe: any number of lifting surfaces, bodies (fuselage, nacelles, booms),
//! rotors (each with an axis that can tilt), landing-gear legs and mass items. A conventional
//! airplane, a tiltrotor and a lift-plus-cruise eVTOL are all instances of the same structure,
//! so new configurations need no new types.
//!
//! Axes: x aft from the nose, y to the right (starboard), z up. SI units (m, kg, deg).

use serde::{Deserialize, Serialize};

pub type V3 = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceRole {
    Wing,
    Canard,
    HorizontalTail,
    VerticalTail,
    VTail,
    RearWing,
    Winglet,
}

impl SurfaceRole {
    pub fn label(self) -> &'static str {
        match self {
            SurfaceRole::Wing => "wing",
            SurfaceRole::Canard => "canard",
            SurfaceRole::HorizontalTail => "horizontal tail",
            SurfaceRole::VerticalTail => "vertical tail",
            SurfaceRole::VTail => "V-tail",
            SurfaceRole::RearWing => "rear wing",
            SurfaceRole::Winglet => "winglet",
        }
    }
}

/// Planform station of a lifting surface. `y` is the lateral (or, for a vertical surface, the
/// vertical) distance from the root along the span.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Section {
    pub y: f64,
    pub chord: f64,
    /// Leading-edge x offset from the root leading edge (m).
    pub x_le: f64,
    /// Out-of-plane offset (dihedral), m.
    pub z: f64,
    /// Twist about the quarter chord, deg (nose up positive).
    pub twist: f64,
    /// Airfoil thickness ratio at this section.
    pub tc: f64,
    /// NACA 4-digit camber (fraction of chord) and its position.
    pub camber: f64,
    pub camber_pos: f64,
}

/// What a hinged control surface is for; sets the analysis and whether it moves symmetrically.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlKind {
    Aileron,
    Flap,
    Elevator,
    Rudder,
    /// Pitch and roll on a tailless wing (drawn as a symmetric elevator).
    Elevon,
}

impl ControlKind {
    pub const ALL: [ControlKind; 5] = [
        ControlKind::Aileron,
        ControlKind::Flap,
        ControlKind::Elevator,
        ControlKind::Rudder,
        ControlKind::Elevon,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ControlKind::Aileron => "aileron",
            ControlKind::Flap => "flap",
            ControlKind::Elevator => "elevator",
            ControlKind::Rudder => "rudder",
            ControlKind::Elevon => "elevon",
        }
    }
    /// The two halves of a symmetric surface move in opposite senses (roll control).
    pub fn antisymmetric(self) -> bool {
        matches!(self, ControlKind::Aileron)
    }
}

/// A hinged trailing-edge control surface on a lifting surface: a span range (fractions of the
/// semi-span from the root), the chord fraction behind the hinge line and a deflection (deg,
/// trailing edge down positive; for an aileron the starboard one).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub name: String,
    pub kind: ControlKind,
    pub y0: f64,
    pub y1: f64,
    pub chord_frac: f64,
    #[serde(default)]
    pub deflection_deg: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Surface {
    pub name: String,
    pub role: SurfaceRole,
    /// Root leading-edge position (m).
    pub root_le: V3,
    /// Mirrored about y = 0 (wings, tails). Vertical surfaces set `vertical`.
    pub symmetric: bool,
    /// The span runs along +z (fin) instead of +/-y; `cant_deg` rotates it about x (V-tail).
    pub vertical: bool,
    pub cant_deg: f64,
    pub incidence_deg: f64,
    /// Yaw about the vertical axis through the root leading edge, deg (nose right positive in the
    /// top view means +y; applied to the whole surface, mirror half included).
    #[serde(default)]
    pub yaw_deg: f64,
    pub sections: Vec<Section>,
    /// A section shape per entry of `sections` (same length) when the surface uses real airfoils;
    /// empty means the NACA 4-digit shape of each section's `tc`, `camber` and `camber_pos`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<crate::airfoil::Profile>,
    /// Hinged control surfaces (drawn in the 3D view; the wing mesh itself stays whole).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<Control>,
    /// Wing-body fillet radius (m); lowers the interference factor of a low wing (Raymer 12.x).
    #[serde(default)]
    pub fillet_m: f64,
}

impl Surface {
    /// Airfoil outline (`n` points per side, see [`crate::airfoil::outline`]) at span station `y`:
    /// the blend of the section profiles when the surface has them, else the NACA 4-digit shape.
    pub fn outline_at(&self, y: f64, n: usize) -> Vec<[f64; 2]> {
        let s = &self.sections;
        if self.profiles.len() == s.len() && !s.is_empty() {
            let p = &self.profiles;
            if y <= s[0].y {
                return p[0].outline(n);
            }
            for i in 1..s.len() {
                if y <= s[i].y {
                    let t = (y - s[i - 1].y) / (s[i].y - s[i - 1].y).max(1e-12);
                    return crate::airfoil::Profile::blend(&p[i - 1], &p[i], t).outline(n);
                }
            }
            return p[s.len() - 1].outline(n);
        }
        crate::airfoil::outline(
            self.interp(y, |q| q.tc),
            self.interp(y, |q| q.camber),
            self.interp(y, |q| q.camber_pos),
            n,
        )
    }

    /// Semi-span (m) measured along the span coordinate.
    /// Zero-lift angle of attack (deg, negative for positive camber) of section `i`.
    pub fn alpha_l0_deg(&self, i: usize) -> f64 {
        let a = if self.profiles.len() == self.sections.len() {
            self.profiles[i].alpha_l0()
        } else {
            let q = &self.sections[i];
            crate::airfoil::alpha_l0_naca(q.camber, q.camber_pos)
        };
        a.to_degrees()
    }

    pub fn semi_span(&self) -> f64 {
        self.sections.last().map(|s| s.y).unwrap_or(0.0)
    }
    /// Projected area of both halves (m2), trapezoidal over sections.
    pub fn area(&self) -> f64 {
        let half: f64 = self
            .sections
            .windows(2)
            .map(|w| 0.5 * (w[0].chord + w[1].chord) * (w[1].y - w[0].y))
            .sum();
        if self.symmetric {
            2.0 * half
        } else {
            half
        }
    }
    pub fn span(&self) -> f64 {
        if self.symmetric {
            2.0 * self.semi_span()
        } else {
            self.semi_span()
        }
    }
    pub fn aspect_ratio(&self) -> f64 {
        let s = self.area();
        if s > 0.0 {
            self.span().powi(2) / s
        } else {
            0.0
        }
    }
    /// Chord at span station `y` (linear between sections).
    pub fn chord_at(&self, y: f64) -> f64 {
        self.interp(y, |s| s.chord)
    }
    pub fn x_le_at(&self, y: f64) -> f64 {
        self.interp(y, |s| s.x_le)
    }
    pub fn interp(&self, y: f64, f: impl Fn(&Section) -> f64) -> f64 {
        let s = &self.sections;
        if y <= s[0].y {
            return f(&s[0]);
        }
        for w in s.windows(2) {
            if y <= w[1].y {
                let t = (y - w[0].y) / (w[1].y - w[0].y).max(1e-12);
                return f(&w[0]) * (1.0 - t) + f(&w[1]) * t;
            }
        }
        f(s.last().unwrap())
    }
    /// Mean aerodynamic chord (m) and the span station where it lies, plus its leading-edge x.
    pub fn mac(&self) -> (f64, f64, f64) {
        let (mut a, mut c2, mut yc, mut xc) = (0.0, 0.0, 0.0, 0.0);
        for w in self.sections.windows(2) {
            let n = 20;
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                let y = w[0].y + t * (w[1].y - w[0].y);
                let dy = (w[1].y - w[0].y) / n as f64;
                let c = self.chord_at(y);
                a += c * dy;
                c2 += c * c * dy;
                yc += c * y * dy;
                xc += c * self.x_le_at(y) * dy;
            }
        }
        if a <= 0.0 {
            return (0.0, 0.0, 0.0);
        }
        (c2 / a, yc / a, xc / a)
    }
    /// Aerodynamic-centre x (25 % MAC) in aircraft coordinates.
    pub fn x_ac(&self) -> f64 {
        let (mac, _, xle) = self.mac();
        self.root_le[0] + xle + 0.25 * mac
    }
    pub fn sweep_deg_at(&self, frac: f64) -> f64 {
        let n = self.sections.len();
        if n < 2 {
            return 0.0;
        }
        let (a, b) = (&self.sections[0], &self.sections[n - 1]);
        let xa = a.x_le + frac * a.chord;
        let xb = b.x_le + frac * b.chord;
        ((xb - xa) / (b.y - a.y).max(1e-9)).atan().to_degrees()
    }
}

/// One station of a body: width and height at `x`, vertical centre `zc`, superellipse exponent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodySection {
    pub x: f64,
    pub width: f64,
    pub height: f64,
    pub zc: f64,
    /// 2 = ellipse, larger = boxier.
    pub n: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyRole {
    Fuselage,
    Nacelle,
    Boom,
    /// Strut from a boom to the wing (or the fuselage).
    Pylon,
    Pod,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Body {
    pub name: String,
    pub role: BodyRole,
    /// y offset of the body axis (0 for the fuselage); mirrored if `symmetric`.
    pub y: f64,
    pub symmetric: bool,
    pub sections: Vec<BodySection>,
}

impl Body {
    pub fn length(&self) -> f64 {
        match (self.sections.first(), self.sections.last()) {
            (Some(a), Some(b)) => b.x - a.x,
            _ => 0.0,
        }
    }
    pub fn x_start(&self) -> f64 {
        self.sections.first().map(|s| s.x).unwrap_or(0.0)
    }
    pub fn max_width(&self) -> f64 {
        self.sections.iter().map(|s| s.width).fold(0.0, f64::max)
    }
    pub fn max_height(&self) -> f64 {
        self.sections.iter().map(|s| s.height).fold(0.0, f64::max)
    }
    /// Section at `x` (linear interpolation; zero size outside the body).
    pub fn at(&self, x: f64) -> BodySection {
        let s = &self.sections;
        if s.is_empty() || x < s[0].x || x > s[s.len() - 1].x {
            return BodySection {
                x,
                width: 0.0,
                height: 0.0,
                zc: 0.0,
                n: 2.0,
            };
        }
        for w in s.windows(2) {
            if x <= w[1].x {
                let t = (x - w[0].x) / (w[1].x - w[0].x).max(1e-12);
                let l = |a: f64, b: f64| a * (1.0 - t) + b * t;
                return BodySection {
                    x,
                    width: l(w[0].width, w[1].width),
                    height: l(w[0].height, w[1].height),
                    zc: l(w[0].zc, w[1].zc),
                    n: l(w[0].n, w[1].n),
                };
            }
        }
        s[s.len() - 1].clone()
    }
    /// Cross-section area (m2) at `x` from the superellipse (exact Gamma-function form).
    pub fn area_at(&self, x: f64) -> f64 {
        let s = self.at(x);
        superellipse_area(s.width, s.height, s.n)
    }
    pub fn volume(&self) -> f64 {
        let n = 400;
        let (x0, l) = (self.x_start(), self.length());
        (0..n)
            .map(|i| self.area_at(x0 + (i as f64 + 0.5) / n as f64 * l) * l / n as f64)
            .sum()
    }
}

/// Area of the superellipse |x/a|^n + |z/b|^n = 1 with full width `w` and height `h`.
pub fn superellipse_area(w: f64, h: f64, n: f64) -> f64 {
    let n = n.max(1.0);
    w * h * gamma(1.0 + 1.0 / n).powi(2) / gamma(1.0 + 2.0 / n)
}

/// Lanczos approximation of the Gamma function (x > 0).
pub fn gamma(x: f64) -> f64 {
    const G: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    let x = x - 1.0;
    let mut a = G[0];
    let t = x + 7.5;
    for (i, g) in G.iter().enumerate().skip(1) {
        a += g / (x + i as f64);
    }
    (2.0 * std::f64::consts::PI).sqrt() * t.powf(x + 0.5) * (-t).exp() * a
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RotorKind {
    /// Single main rotor of a helicopter.
    Main,
    /// Anti-torque or auxiliary rotor.
    Tail,
    /// Lift rotor that is stopped or stowed in cruise.
    Lift,
    /// Rotor or propeller that tilts between hover and cruise.
    Tilting,
    /// Fixed forward propeller.
    Propeller,
}

/// A rotor or propeller disk. `axis_hover` and `axis_cruise` are unit thrust directions; a tilting
/// rotor rotates about the y axis through `hub` from one to the other.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rotor {
    pub name: String,
    pub kind: RotorKind,
    pub hub: V3,
    pub radius: f64,
    pub blades: u32,
    pub axis_hover: V3,
    pub axis_cruise: V3,
    /// Current tilt, 0 = hover axis, 90 = cruise axis (deg).
    pub tilt_deg: f64,
    /// Tilt pivot (on the nacelle, m) of a tilting rotor built from rotorcraft data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<V3>,
    /// Unit tilt axis through `pivot` (the y axis for the rotors built here).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt_axis: Option<V3>,
    /// Tilt range `[min, max]` in degrees from the hover axis (conversion corridor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt_range_deg: Option<[f64; 2]>,
    /// A lift rotor that is stopped and stowed in cruise (blades locked along the flow): drawn as a bar,
    /// left out of the cruise overlap check.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stowed_in_cruise: bool,
}

impl Rotor {
    pub fn disk_area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }
    /// Unit thrust axis at the current tilt.
    pub fn axis(&self) -> V3 {
        let t = (self.tilt_deg / 90.0).clamp(0.0, 1.0);
        let a = self.axis_hover;
        let b = self.axis_cruise;
        // Spherical-ish blend in the x-z plane (rotation about y).
        let ang = |v: V3| v[2].atan2(v[0]);
        let th = ang(a) * (1.0 - t) + ang(b) * t;
        [th.cos(), 0.0, th.sin()]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GearLeg {
    pub name: String,
    /// Strut attachment point on the airframe.
    pub attach: V3,
    /// Wheel centre when the strut is extended.
    pub wheel: V3,
    pub tire_diameter: f64,
    pub tire_width: f64,
    pub wheels: u32,
    pub symmetric: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MassItem {
    pub name: String,
    pub group: String,
    pub mass: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// A labelled region along the fuselage (cockpit, payload bay, ...), for the layout view.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Compartment {
    pub name: String,
    pub x0: f64,
    pub x1: f64,
    pub volume: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Airframe {
    pub name: String,
    pub surfaces: Vec<Surface>,
    pub bodies: Vec<Body>,
    pub rotors: Vec<Rotor>,
    /// Optional blade stations: propeller and tilting rotors are meshed with lofted blades
    /// instead of a flat disk (see `blades::BladeSet`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blades: Option<crate::blades::BladeSet>,
    pub gear: Vec<GearLeg>,
    pub masses: Vec<MassItem>,
    pub compartments: Vec<Compartment>,
    /// Fuselage nose-down tangent: ground line z for the wheels' bottom (m).
    pub ground_z: f64,
}

impl Airframe {
    pub fn surface(&self, role: SurfaceRole) -> Option<&Surface> {
        self.surfaces.iter().find(|s| s.role == role)
    }
    pub fn fuselage(&self) -> Option<&Body> {
        self.bodies.iter().find(|b| b.role == BodyRole::Fuselage)
    }
    /// Overall (length, span, height) bounding box in metres.
    pub fn extents(&self) -> (f64, f64, f64) {
        let (mut x0, mut x1, mut y1, mut z0, mut z1) =
            (f64::MAX, f64::MIN, 0.0f64, f64::MAX, f64::MIN);
        for b in &self.bodies {
            for s in &b.sections {
                x0 = x0.min(s.x);
                x1 = x1.max(s.x);
                y1 = y1.max(b.y.abs() + s.width / 2.0);
                z0 = z0.min(s.zc - s.height / 2.0);
                z1 = z1.max(s.zc + s.height / 2.0);
            }
        }
        for s in &self.surfaces {
            for sec in &s.sections {
                x0 = x0.min(s.root_le[0] + sec.x_le);
                x1 = x1.max(s.root_le[0] + sec.x_le + sec.chord);
                if s.vertical {
                    z1 = z1.max(s.root_le[2] + sec.y);
                } else {
                    y1 = y1.max(s.root_le[1].abs() + sec.y * s.cant_deg.to_radians().cos());
                    z1 = z1.max(s.root_le[2] + sec.z + sec.y * s.cant_deg.to_radians().sin());
                }
            }
        }
        for r in &self.rotors {
            y1 = y1.max(r.hub[1].abs() + r.radius);
            z1 = z1.max(r.hub[2] + r.radius);
            x1 = x1.max(r.hub[0] + r.radius);
            x0 = x0.min(r.hub[0] - r.radius);
        }
        for g in &self.gear {
            z0 = z0.min(g.wheel[2] - g.tire_diameter / 2.0);
        }
        (x1 - x0, 2.0 * y1, z1 - z0)
    }
    pub fn total_mass(&self) -> f64 {
        self.masses.iter().map(|m| m.mass).sum()
    }
    pub fn cg(&self) -> V3 {
        let m = self.total_mass().max(1e-9);
        let s =
            |f: fn(&MassItem) -> f64| self.masses.iter().map(|i| i.mass * f(i)).sum::<f64>() / m;
        [s(|i| i.x), s(|i| i.y), s(|i| i.z)]
    }
}
