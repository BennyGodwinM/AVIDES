//! Rotors from rotorcraft data: when `[oml.rotorcraft]` is present (a `acd_core::rotorcraft::VtolProject`)
//! the rotor counts, radii, blade counts, roles, mounting and tilt range come from it instead of the class
//! tables.
//!
//! * `lift` groups become fixed vertical-axis `RotorKind::Lift` rotors in rows beside the fuselage, ahead
//!   of the wing leading edge and behind the trailing edge (so no disc sits over the wing or the body),
//!   joined by a boom each side (`mount = "wingtip"` puts the row at the wing tip instead). A group with
//!   `stowed_in_cruise` is drawn as a stopped bar in cruise and left out of the cruise overlap check.
//! * `tilt` groups become `RotorKind::Tilting` rotors on tip nacelles: hover axis up, cruise axis forward,
//!   tilt axis along y through the pivot on the nacelle, tilt range from the conversion corridor
//!   (`rotorcraft_ext::tilt_corridor`).
//! * `cruise` groups become fixed forward propellers: `mount` `tail` or `nose` (a row on the fuselage),
//!   `wingtip` or `boom` (pairs), or `auto` (an odd one at the tail, pairs on the wing trailing edge).
//!
//! Every group has its own radius (`rotorcraft::size` returns it: the group's `radius_m`, or the radius
//! the disk loading leaves for the groups without one) and blade count (default 3). The rotorcraft data has
//! no propeller diameter for a cruise group without `radius_m`: it is sized from the cruise shaft power
//! per propeller with Raymer Eq. 10.23 (`D = K_p P^0.25`, a rule of thumb) and falls back to
//! `CRUISE_RADIUS_RATIO` of the lifting rotor radius when the cruise power is not available. Spacing and
//! disk loading are checked and put in the report notes. Clearances are gaps between the disc edges (m);
//! negative is an overlap.

use crate::model::*;
use acd_core::rotorcraft::{self, RotorMount, RotorRole, VtolProject, VtolSolution};

/// Fallback cruise propeller radius as a fraction of the lifting rotor radius (used when the cruise
/// power is not available to size the propeller).
pub const CRUISE_RADIUS_RATIO: f64 = 0.4;
/// Centre spacing of neighbouring discs in radii (5 % gap between tips).
const SPACING: f64 = 2.1;
/// Fuselage side to the nearest disc edge, in radii.
const FUS_GAP: f64 = 0.15;
const G: f64 = 9.80665;

/// How a group radius was found, for the report.
#[derive(Clone, Debug, PartialEq)]
pub enum RadiusSource {
    /// `radius_m` of the group.
    Given,
    /// Rotorcraft sizing (disk loading shared by the groups without `radius_m`).
    Sizing,
    /// Cruise propeller from shaft power per propeller (kW), Raymer Eq. 10.23.
    Raymer(f64),
    /// `CRUISE_RADIUS_RATIO` of the lifting rotor radius (cruise power not available).
    Ratio,
}

/// One rotor group with the numbers the OML builds it from.
#[derive(Clone, Debug)]
pub struct GroupPlan {
    pub name: String,
    pub role: RotorRole,
    pub count: u32,
    pub radius: f64,
    pub blades: u32,
    pub mount: RotorMount,
    pub stowed: bool,
    pub source: RadiusSource,
}

/// Sizing result and tilt corridor of the rotorcraft data, computed once per design.
#[derive(Clone, Debug)]
pub struct RotorPlan {
    pub project: VtolProject,
    pub sol: VtolSolution,
    pub groups: Vec<GroupPlan>,
    pub n_lift: u32,
    pub n_tilt: u32,
    pub n_cruise: u32,
    /// Tilt range `[min, max]` (deg from the hover axis) over the conversion corridor.
    pub tilt_range: [f64; 2],
    pub notes: Vec<String>,
}

impl RotorPlan {
    /// Size the rotorcraft project and find the tilt range. `Err` carries a message for the notes.
    pub fn new(p: &VtolProject) -> Result<RotorPlan, String> {
        let sol = rotorcraft::size(p).map_err(|e| format!("rotorcraft data: {e}"))?;
        let count = |r: RotorRole| {
            p.rotors
                .iter()
                .filter(|g| g.role == r)
                .map(|g| g.count)
                .sum::<u32>()
        };
        let (n_lift, n_tilt, n_cruise) = (
            count(RotorRole::Lift),
            count(RotorRole::Tilt),
            count(RotorRole::Cruise),
        );
        let mut notes = Vec::new();
        // Cruise shaft power per propeller: all propellers (cruise groups and tilt rotors) share it.
        let n_prop = n_cruise + n_tilt;
        let kw_each = sol.cruise_power_w / 1000.0 / n_prop.max(1) as f64;
        let groups = p
            .rotors
            .iter()
            .zip(&sol.groups)
            .map(|(g, s)| {
                let blades = s.blades;
                let (radius, source) = match (g.radius_m, s.radius_m) {
                    (Some(r), _) => (r, RadiusSource::Given),
                    (None, Some(r)) => (r, RadiusSource::Sizing),
                    (None, None) => cruise_radius(kw_each, blades, sol.rotor_radius_m),
                };
                GroupPlan {
                    name: g.name.clone(),
                    role: g.role,
                    count: g.count,
                    radius,
                    blades,
                    mount: g.mount,
                    stowed: g.stowed_in_cruise,
                    source,
                }
            })
            .collect();
        let mut tilt_range = [0.0, 90.0];
        if n_tilt > 0 {
            match acd_core::rotorcraft_ext::tilt_corridor(p, sol.gross_weight_n, 21) {
                Ok(c) => {
                    let lo = c
                        .rows
                        .iter()
                        .filter_map(|r| r.tilt_min_deg)
                        .fold(f64::NAN, f64::min);
                    let hi = c
                        .rows
                        .iter()
                        .filter_map(|r| r.tilt_max_deg)
                        .fold(f64::NAN, f64::max);
                    if lo.is_finite() && hi.is_finite() {
                        tilt_range = [lo, hi];
                    } else {
                        notes.push("Tilt corridor has no feasible tilt angle; the tilt range is set to 0 to 90 deg.".into());
                    }
                }
                Err(e) => notes.push(format!(
                    "Tilt corridor not available ({e}); the tilt range is set to 0 to 90 deg."
                )),
            }
        }
        Ok(RotorPlan {
            project: p.clone(),
            sol,
            groups,
            n_lift,
            n_tilt,
            n_cruise,
            tilt_range,
            notes,
        })
    }
    /// Radius of a rotor of the equal-radius lifting disk (`rotorcraft::size`); the unit of the spacing
    /// report.
    pub fn radius(&self) -> f64 {
        self.sol.rotor_radius_m
    }
    /// Radius of the first cruise group (the propeller radius when there is one group).
    pub fn cruise_radius(&self) -> f64 {
        self.groups
            .iter()
            .find(|g| g.role == RotorRole::Cruise)
            .map_or(CRUISE_RADIUS_RATIO * self.sol.rotor_radius_m, |g| g.radius)
    }
    fn role_groups(&self, role: RotorRole) -> impl Iterator<Item = &GroupPlan> {
        self.groups.iter().filter(move |g| g.role == role)
    }
    /// Largest radius among the lift and tilt groups.
    fn r_max_lifting(&self) -> f64 {
        self.groups
            .iter()
            .filter(|g| g.role != RotorRole::Cruise)
            .map(|g| g.radius)
            .fold(0.0, f64::max)
    }
}

/// Cruise propeller radius for a group without `radius_m`: Raymer Eq. 10.23 from the shaft power of one
/// propeller (kW), a rule of thumb; `CRUISE_RADIUS_RATIO` of the lifting rotor radius `r_lift` when the
/// power is not available (zero, negative or not finite).
pub fn cruise_radius(kw_each: f64, blades: u32, r_lift: f64) -> (f64, RadiusSource) {
    if kw_each.is_finite() && kw_each > 0.0 {
        (
            0.5 * crate::prop::raymer_diameter(kw_each, blades),
            RadiusSource::Raymer(kw_each),
        )
    } else {
        (CRUISE_RADIUS_RATIO * r_lift, RadiusSource::Ratio)
    }
}

/// What `place` builds. `cruise` is kept apart because the caller replaces the engine propellers with it.
#[derive(Default)]
pub struct Placed {
    pub lift_tilt: Vec<Rotor>,
    pub cruise: Vec<Rotor>,
    pub bodies: Vec<Body>,
    /// Engine centres for the mass model (tilt nacelles).
    pub engine_cgs: Vec<(f64, f64, f64)>,
    /// Notes on mount hints that could not be followed.
    pub notes: Vec<String>,
}

fn nacelle(name: &str, y: f64, x0: f64, len: f64, d: f64, z: f64) -> Body {
    let n = 16;
    let sections = (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let f = if t < 0.12 {
                (1.0 - (1.0 - t / 0.12).powi(2)).sqrt()
            } else if t > 0.65 {
                1.0 - 0.45 * ((t - 0.65) / 0.35).powf(1.5)
            } else {
                1.0
            };
            BodySection {
                x: x0 + t * len,
                width: d * f.max(0.02),
                height: d * f.max(0.02),
                zc: z,
                n: 2.0,
            }
        })
        .collect();
    Body {
        name: name.into(),
        role: BodyRole::Nacelle,
        y,
        symmetric: false,
        sections,
    }
}

fn boom(name: &str, y: f64, xa: f64, xb: f64, r: f64, z: f64) -> Body {
    Body {
        name: name.into(),
        role: BodyRole::Boom,
        y,
        symmetric: false,
        sections: (0..=10)
            .map(|i| {
                let t = i as f64 / 10.0;
                let f = if t < 0.06 {
                    (t / 0.06).sqrt()
                } else if t > 0.9 {
                    1.0 - 0.7 * (t - 0.9) / 0.1
                } else {
                    1.0
                };
                BodySection {
                    x: xa + t * (xb - xa),
                    width: 0.28 * r.max(0.5) * f.max(0.05),
                    height: 0.22 * r.max(0.5) * f.max(0.05),
                    zc: z,
                    n: 2.0,
                }
            })
            .collect(),
    }
}

fn lift_rotor(tag: &str, hub: V3, radius: f64, blades: u32, stowed: bool) -> Rotor {
    Rotor {
        name: format!("Lift rotor {tag}"),
        kind: RotorKind::Lift,
        hub,
        radius,
        blades,
        axis_hover: [0.0, 0.0, 1.0],
        axis_cruise: [0.0, 0.0, 1.0],
        tilt_deg: 0.0,
        pivot: None,
        tilt_axis: None,
        tilt_range_deg: None,
        stowed_in_cruise: stowed,
    }
}

fn propeller(name: String, hub: V3, radius: f64, blades: u32) -> Rotor {
    Rotor {
        name,
        kind: RotorKind::Propeller,
        hub,
        radius,
        blades,
        axis_hover: [1.0, 0.0, 0.0],
        axis_cruise: [1.0, 0.0, 0.0],
        tilt_deg: 90.0,
        pivot: None,
        tilt_axis: None,
        tilt_range_deg: None,
        stowed_in_cruise: false,
    }
}

fn side_name(sg: f64) -> &'static str {
    if sg > 0.0 {
        "R"
    } else {
        "L"
    }
}

/// The stopped blades of a stowed lift rotor: a bar along x through the hub, `2 R` long, as a
/// closed rectangle (4 corners).
pub fn stowed_bar(r: &Rotor) -> [V3; 4] {
    let w = 0.06 * r.radius;
    let h = r.hub;
    [
        [h[0] - r.radius, h[1] - w, h[2]],
        [h[0] + r.radius, h[1] - w, h[2]],
        [h[0] + r.radius, h[1] + w, h[2]],
        [h[0] - r.radius, h[1] + w, h[2]],
    ]
}

/// Offsets (m) of `n` discs of radius `r` in a symmetric row across y.
fn row_offsets(n: u32, r: f64) -> Vec<f64> {
    (0..n)
        .map(|i| (i as f64 - (n as f64 - 1.0) / 2.0) * SPACING * r)
        .collect()
}

/// Rotor radius that sizes a boom: its width and height scale with it (never below 0.5 m).
fn boom_scale(r: f64) -> f64 {
    r.max(0.5)
}

/// Stations (centre x, chord length) of the pylons of one boom: at least two, more with the boom length (one
/// per 2.5 rotor radii of boom), spread over the middle of the wing chord (18 % to 82 %), each 10 % of the
/// chord long and never closer than 1.2 lengths. The boom must cover them: see `boom_span`.
fn pylon_stations(wing: &Surface, y: f64, x_a: f64, x_b: f64, r: f64) -> Vec<(f64, f64)> {
    let le = wing.root_le[0] + wing.x_le_at(y);
    let c = wing.chord_at(y);
    let len_p = 0.10 * c;
    let (lo, hi) = (le + 0.18 * c + 0.5 * len_p, le + 0.82 * c - 0.5 * len_p);
    let n_geo = (((hi - lo) / (1.2 * len_p)).floor() as usize + 1).max(2);
    let n = (((x_b - x_a) / (2.5 * r)).ceil() as usize)
        .clamp(2, 5)
        .min(n_geo);
    (0..n)
        .map(|i| (lo + (hi - lo) * i as f64 / (n - 1) as f64, len_p))
        .collect()
}

/// The x range of a boom at span station `y` (m, |y|) widened to reach the pylons: a boom whose rotors are all
/// ahead of (or all behind) the wing would end before the wing otherwise.
pub fn boom_span(wing: &Surface, y: f64, x_a: f64, x_b: f64) -> (f64, f64) {
    let le = wing.root_le[0] + wing.x_le_at(y);
    let c = wing.chord_at(y);
    (x_a.min(le + 0.12 * c), x_b.max(le + 0.92 * c))
}

/// Highest point (z, m) of the wing surface at span station `y` over the chord fractions 0.1 to 0.9 (airfoil
/// camber and thickness, plus a bound for incidence and twist).
fn wing_top(wing: &Surface, y: f64) -> f64 {
    let z_w = wing.root_le[2] + wing.interp(y, |s| s.z);
    let c = wing.chord_at(y);
    let (tc, m, p) = (
        wing.interp(y, |s| s.tc),
        wing.interp(y, |s| s.camber),
        wing.interp(y, |s| s.camber_pos),
    );
    let th = (wing.incidence_deg + wing.interp(y, |s| s.twist))
        .abs()
        .to_radians();
    let prof = (1..=9)
        .map(|i| {
            let u = i as f64 / 10.0;
            crate::airfoil::camber_line(u, m, p).0 + crate::airfoil::half_thickness(u, tc)
        })
        .fold(0.0, f64::max);
    z_w + c * prof + 0.75 * c * th.sin()
}

/// Height (m) of the pylon station at `x`: from the wing mean plane (inside the wing) up to the boom axis, or 0
/// when the boom axis is not above the wing.
fn pylon_z(wing: &Surface, y: f64, z_boom: f64) -> Option<(f64, f64)> {
    let z_w = wing.root_le[2] + wing.interp(y, |s| s.z);
    (z_boom > z_w + 0.05).then_some((z_w, z_boom))
}

/// Horizontal half width (m) of a body at `x`, height `z` (None when `z` is outside the body).
fn half_width_at(b: &Body, x: f64, z: f64) -> Option<f64> {
    let s = b.at(x);
    if s.width <= 0.0 || s.height <= 0.0 {
        return None;
    }
    let u = ((z - s.zc) / (0.5 * s.height)).abs();
    (u < 1.0).then(|| 0.5 * s.width * (1.0 - u.powf(s.n)).powf(1.0 / s.n))
}

/// A vertical strut body of full height `z0..z1` and thickness `t`, lens-shaped in plan, over x = `xc` +/- `len/2`.
fn pylon_body(name: String, y: f64, xc: f64, len: f64, t: f64, z0: f64, z1: f64) -> Body {
    let n = 8;
    Body {
        name,
        role: BodyRole::Pylon,
        y,
        symmetric: false,
        sections: (0..=n)
            .map(|i| {
                let u = i as f64 / n as f64;
                // Elliptic plan: round nose, thin trailing edge.
                let f = (1.0 - (2.0 * u - 1.0).powi(2)).max(0.0).sqrt();
                BodySection {
                    x: xc + (u - 0.5) * len,
                    width: t * f.max(0.05),
                    height: z1 - z0,
                    zc: 0.5 * (z0 + z1),
                    n: 3.0,
                }
            })
            .collect(),
    }
}

/// A horizontal brace body between `y_in` and `y_out` (|y|), thickness `h` (height), over x = `xc` +/- `len/2`.
fn brace_body(
    name: String,
    sg: f64,
    xc: f64,
    len: f64,
    y_in: f64,
    y_out: f64,
    z: f64,
    h: f64,
) -> Body {
    let n = 8;
    Body {
        name,
        role: BodyRole::Pylon,
        y: sg * 0.5 * (y_in + y_out),
        symmetric: false,
        sections: (0..=n)
            .map(|i| {
                let u = i as f64 / n as f64;
                let f = (1.0 - (2.0 * u - 1.0).powi(2)).max(0.0).sqrt();
                BodySection {
                    x: xc + (u - 0.5) * len,
                    width: y_out - y_in,
                    height: h * f.max(0.05),
                    zc: z,
                    n: 4.0,
                }
            })
            .collect(),
    }
}

/// Pylons of one boom: short struts from the wing up to the boom (at least two, more with the boom length), and,
/// when the boom is inboard (its axis inside 55 % of the semi-span) and the fuselage reaches the boom height at
/// the pylon station, a brace to the fuselage side at the fore-most station. `y` is |y| of the boom, `sg` the side,
/// `x_a`/`x_b` the x range of the boom, `r` the rotor radius. The pylons sit in the wing chord band, where no lift
/// disc is (the discs are ahead of and behind the wing, or above the pylons).
#[allow(clippy::too_many_arguments)]
pub fn pylons(
    wing: &Surface,
    fus: &Body,
    sg: f64,
    y: f64,
    z_boom: f64,
    x_a: f64,
    x_b: f64,
    r: f64,
) -> Vec<Body> {
    let Some((z_w, z_top)) = pylon_z(wing, y, z_boom) else {
        return Vec::new();
    };
    let side = if sg > 0.0 { "right" } else { "left" };
    let t = 0.5 * 0.28 * boom_scale(r);
    let mut out = Vec::new();
    for (i, (xc, len)) in pylon_stations(wing, y, x_a, x_b, r).into_iter().enumerate() {
        out.push(pylon_body(
            format!("Pylon ({side}) {}", i + 1),
            sg * y,
            xc,
            len,
            t,
            z_w,
            z_top,
        ));
        if i == 0 && y < 0.55 * wing.semi_span() {
            // The brace runs at the boom axis height into the fuselage side, if the fuselage is there.
            if let Some(hw) = half_width_at(fus, xc, z_boom) {
                let y_in = (0.6 * hw).max(0.0);
                let h_b = 0.5 * 0.22 * boom_scale(r);
                let clear = (0..=8).all(|k| {
                    let yy = y_in + (y - y_in) * k as f64 / 8.0;
                    z_boom - 0.5 * h_b > wing_top(wing, yy)
                });
                if y - y_in > 0.1 && clear {
                    out.push(brace_body(
                        format!("Pylon brace ({side})"),
                        sg,
                        xc,
                        3.0 * len,
                        y_in,
                        y,
                        z_boom,
                        0.5 * 0.22 * boom_scale(r),
                    ));
                }
            }
        }
    }
    out
}

/// Report note on the pylons among `bodies` (empty without any).
pub fn pylon_notes(bodies: &[Body]) -> Vec<String> {
    let struts = bodies
        .iter()
        .filter(|b| b.role == BodyRole::Pylon && !b.name.contains("brace"))
        .count();
    let braces = bodies
        .iter()
        .filter(|b| b.role == BodyRole::Pylon && b.name.contains("brace"))
        .count();
    let booms = bodies.iter().filter(|b| b.role == BodyRole::Boom).count();
    if struts == 0 {
        return Vec::new();
    }
    let mut n = format!(
        "Pylons: {struts} streamlined struts join the {booms} lift-rotor booms to the wing (at least two per boom, one more per 2.5 rotor radii of boom length, in the 18 to 82 % chord band), so the booms are structurally connected and fuse with the airframe in the united STEP"
    );
    if braces > 0 {
        n.push_str(&format!(
            "; {braces} horizontal brace(s) join inboard booms to the fuselage side"
        ));
    }
    n.push_str(". The struts lie under or between the hover discs and do not intersect them (placeholder sizing, not a structural design).");
    vec![n]
}

/// A lift row line: y of the hubs and the rotors on it per side, for the boom.
struct BoomLine {
    y: f64,
    z_boom: f64,
    /// Fore-most and aft-most hub of the rotors on it, and the aft-most disc edge.
    x_a: f64,
    x_b: f64,
    x_edge: f64,
    r: f64,
    sg: f64,
}

/// Place the rotors on `wing` (the main wing, at its final position) beside a fuselage of half width
/// `fus_half` (the widest section) and length `fus_len`; `tail_z` and `nose_z` are the fuselage axis
/// height at the tail and the nose.
pub fn place(
    plan: &RotorPlan,
    wing: &Surface,
    fus_half: f64,
    fus_len: f64,
    tail_z: f64,
    nose_z: f64,
    fus: &Body,
) -> Placed {
    let semi = wing.semi_span();
    let at = |y: f64| {
        let y = y.abs().min(semi);
        let le = wing.root_le[0] + wing.x_le_at(y);
        let c = wing.chord_at(y);
        let z = wing.root_le[2] + wing.interp(y, |s| s.z);
        (le, c, z)
    };
    let mut out = Placed::default();
    let r_lift = plan.r_max_lifting();
    // Outer edge (|y|) of everything placed so far.
    let mut y_edge = 0.0f64;
    let n_tilt_total = plan.n_tilt;

    // Tilt rotors: nacelle at the tip, pivot on the nacelle axis near its nose.
    {
        let mut y_prev = [f64::NAN; 2];
        let mut r_prev = [0.0f64; 2];
        let mut idx = [0u32; 2];
        let mut stagger = [0u32; 2];
        for g in plan.role_groups(RotorRole::Tilt) {
            let r = g.radius;
            if !matches!(g.mount, RotorMount::Auto | RotorMount::Wingtip) {
                out.notes.push(format!(
                    "Rotor group `{}`: mount `{}` is not available for tilt rotors; they sit on wing-tip nacelles.",
                    g.name,
                    g.mount.name()
                ));
            }
            let y_clear = fus_half + (1.0 + FUS_GAP) * r;
            let y_tip = y_clear.max(semi * 0.98);
            let nz = 0.30 * r;
            let ln = 1.3 * r;
            let per = [g.count.div_ceil(2), g.count / 2];
            for (si, sg) in [1.0f64, -1.0].iter().enumerate() {
                for _ in 0..per[si] {
                    let mut y = if y_prev[si].is_nan() {
                        y_tip
                    } else {
                        y_prev[si] - 1.05 * (r_prev[si] + r)
                    };
                    let mut dx = 0.0;
                    if y < y_clear {
                        y = y_clear;
                        stagger[si] += 1;
                        dx = -(stagger[si] as f64) * SPACING * r;
                    }
                    y_prev[si] = y;
                    r_prev[si] = r;
                    idx[si] += 1;
                    let (le, c, z) = at(y);
                    let x_hub = le + 0.25 * c - 0.3 * nz + dx;
                    let z_hub = z + 0.6 * nz;
                    let two = n_tilt_total == 2;
                    let label = if two {
                        format!("({})", if *sg > 0.0 { "right" } else { "left" })
                    } else {
                        format!("{}{}", side_name(*sg), idx[si])
                    };
                    out.bodies.push(nacelle(
                        &format!("Nacelle {label}"),
                        sg * y,
                        x_hub - 0.2 * nz,
                        ln,
                        nz,
                        z_hub,
                    ));
                    let hub = [x_hub - 0.2 * nz, sg * y, z_hub];
                    out.lift_tilt.push(Rotor {
                        name: if two {
                            format!("Rotor {label}")
                        } else {
                            format!("Tilt rotor {label}")
                        },
                        kind: RotorKind::Tilting,
                        hub,
                        radius: r,
                        blades: g.blades,
                        axis_hover: [0.0, 0.0, 1.0],
                        axis_cruise: [1.0, 0.0, 0.0],
                        tilt_deg: 90.0,
                        pivot: Some(hub),
                        tilt_axis: Some([0.0, 1.0, 0.0]),
                        tilt_range_deg: Some(plan.tilt_range),
                        stowed_in_cruise: false,
                    });
                    out.engine_cgs.push((x_hub + 1.0 * nz, sg * y, z_hub));
                    y_edge = y_edge.max(y + r);
                }
            }
        }
    }

    // Lift rotors: rows ahead of the wing leading edge and behind the trailing edge, one boom line per
    // row position (beside the fuselage, or at the wing tip with `mount = "wingtip"`).
    let lift_start = out.lift_tilt.len();
    let mut lines: Vec<BoomLine> = Vec::new();
    if plan.n_lift > 0 {
        let y_b0 = fus_half + (1.0 + FUS_GAP) * r_lift;
        let (_, _, z_w0) = at(y_b0);
        let z_h = z_w0 + 0.15 * r_lift + 0.11 * r_lift.max(0.5);
        for g in plan.role_groups(RotorRole::Lift) {
            let r = g.radius;
            let tip = match g.mount {
                RotorMount::Wingtip => true,
                RotorMount::Auto | RotorMount::Boom => false,
                m => {
                    out.notes.push(format!(
                        "Rotor group `{}`: mount `{}` is not available for lift rotors; they sit on booms.",
                        g.name,
                        m.name()
                    ));
                    false
                }
            };
            let y_b = if tip {
                (semi * 0.98 - r)
                    .max(y_b0)
                    .max(fus_half + (1.0 + FUS_GAP) * r)
            } else {
                y_b0.max(fus_half + (1.0 + FUS_GAP) * r)
            };
            let (le, c, _) = at(y_b);
            let te = le + c;
            let per = [g.count.div_ceil(2), g.count / 2];
            for (si, sg) in [1.0f64, -1.0].iter().enumerate() {
                let m = per[si] as usize;
                if m == 0 {
                    continue;
                }
                let n_front = m.div_ceil(2);
                let order = (0..n_front)
                    .map(|k| (-1.0f64, k))
                    .chain((0..m - n_front).map(|k| (1.0, k)));
                for (dir, k) in order {
                    // Nearest to the wing first; a rotor that would touch a disc already placed moves
                    // away from the wing in 0.25 R steps. Hover discs must clear every disc; a stowed
                    // rotor is not a disc in cruise, so cruise discs are only checked between rotors
                    // that are both deployed in cruise.
                    let mut x = if dir < 0.0 {
                        le - 1.1 * r - k as f64 * SPACING * r
                    } else {
                        te + 1.1 * r + k as f64 * SPACING * r
                    };
                    for _ in 0..400 {
                        let clear = out.lift_tilt.iter().all(|o| {
                            let g_at = |cruise: bool| {
                                let ax = if cruise && o.kind == RotorKind::Tilting {
                                    o.axis_cruise
                                } else {
                                    o.axis_hover
                                };
                                disc_gap(
                                    [x, sg * y_b, z_h],
                                    [0.0, 0.0, 1.0],
                                    r,
                                    o.hub,
                                    ax,
                                    o.radius,
                                )
                            };
                            let cruise_ok = g.stowed || o.stowed_in_cruise || g_at(true) > 0.05 * r;
                            g_at(false) > 0.05 * r && cruise_ok
                        });
                        if clear {
                            break;
                        }
                        x += dir * 0.25 * r;
                    }
                    out.lift_tilt
                        .push(lift_rotor("", [x, sg * y_b, z_h], r, g.blades, g.stowed));
                    let z_boom = z_h - 0.35 * r.min(1.0).max(0.3);
                    match lines
                        .iter_mut()
                        .find(|l| l.sg == *sg && (l.y - y_b).abs() < 1e-9)
                    {
                        Some(l) => {
                            l.x_a = l.x_a.min(x);
                            l.x_b = l.x_b.max(x);
                            l.x_edge = l.x_edge.max(x + r);
                            l.r = l.r.max(r);
                        }
                        None => lines.push(BoomLine {
                            y: y_b,
                            z_boom,
                            x_a: x,
                            x_b: x,
                            x_edge: x + r,
                            r,
                            sg: *sg,
                        }),
                    }
                    y_edge = y_edge.max(y_b + r);
                }
            }
        }
        // Names run fore to aft on each side.
        let mut lifts = out.lift_tilt.split_off(lift_start);
        for sg in [1.0f64, -1.0] {
            let mut side: Vec<Rotor> = Vec::new();
            let mut rest = Vec::new();
            for r in lifts.drain(..) {
                if r.hub[1] * sg > 0.0 {
                    side.push(r)
                } else {
                    rest.push(r)
                }
            }
            lifts = rest;
            side.sort_by(|a, b| a.hub[0].total_cmp(&b.hub[0]));
            for (k, mut r) in side.into_iter().enumerate() {
                r.name = format!("Lift rotor {}{}", side_name(sg), k + 1);
                out.lift_tilt.push(r);
            }
        }
    }

    // Cruise propellers.
    let mut tail_off = 0.0f64;
    let mut nose_off = 0.0f64;
    let mut side_idx = [0u32; 2];
    let n_groups = plan.role_groups(RotorRole::Cruise).count();
    let mut boom_used = vec![false; lines.len()];
    for g in plan.role_groups(RotorRole::Cruise) {
        let rc = g.radius;
        let base = if n_groups > 1 {
            format!("Cruise propeller {}", g.name)
        } else {
            "Cruise propeller".to_string()
        };
        let mut mount = g.mount;
        if mount == RotorMount::Boom && lines.is_empty() {
            out.notes.push(format!(
                "Rotor group `{}`: mount `boom` needs lift rotor booms; the propellers go on the wing trailing edge.",
                g.name
            ));
            mount = RotorMount::Auto;
        }
        let mut n_left = g.count;
        // Row on the fuselage (tail or nose), or the odd one of an `auto` group at the tail.
        let (row_n, at_nose) = match mount {
            RotorMount::Tail => (n_left, false),
            RotorMount::Nose => (n_left, true),
            RotorMount::Auto => (n_left % 2, false),
            _ => (n_left % 2, false),
        };
        if row_n > 0 {
            if matches!(mount, RotorMount::Wingtip | RotorMount::Boom) {
                out.notes.push(format!(
                    "Rotor group `{}`: the odd propeller goes at the tail.",
                    g.name
                ));
            }
            let (x, z) = if at_nose {
                let x = -0.15 * rc - nose_off;
                nose_off += 0.6 * rc;
                (x, nose_z)
            } else {
                let x = fus_len + 0.15 * rc + tail_off;
                tail_off += 0.6 * rc;
                (x, tail_z)
            };
            let place_name = if at_nose { "nose" } else { "tail" };
            for (i, dy) in row_offsets(row_n, rc).into_iter().enumerate() {
                let name = if row_n == 1 {
                    format!("{base} ({place_name})")
                } else {
                    format!("{base} ({place_name} {})", i + 1)
                };
                out.cruise.push(propeller(name, [x, dy, z], rc, g.blades));
            }
            n_left -= row_n;
        }
        let pairs = n_left / 2;
        for _ in 0..pairs {
            let use_line = mount == RotorMount::Boom && boom_used.iter().any(|u| !u);
            if mount == RotorMount::Boom && !use_line {
                out.notes.push(format!(
                    "Rotor group `{}`: more propeller pairs than boom lines; the rest go on the wing trailing edge.",
                    g.name
                ));
            }
            if use_line {
                // One pusher at the aft end of each side's first free boom line.
                let li = boom_used.iter().position(|u| !u).unwrap();
                let y = lines[li].y;
                let sg0 = lines[li].sg;
                let mate = lines
                    .iter()
                    .position(|l| l.sg == -sg0 && (l.y - y).abs() < 1e-9);
                for l in std::iter::once(li).chain(mate) {
                    let ln = &mut lines[l];
                    let x = ln.x_edge + 0.2 * rc;
                    ln.x_edge = x;
                    ln.x_b = ln.x_b.max(x - 0.4 * ln.r);
                    let sg = ln.sg;
                    side_idx[usize::from(sg < 0.0)] += 1;
                    out.cruise.push(propeller(
                        format!(
                            "{base} {}{}",
                            side_name(sg),
                            side_idx[usize::from(sg < 0.0)]
                        ),
                        [x, sg * ln.y, ln.z_boom],
                        rc,
                        g.blades,
                    ));
                    boom_used[l] = true;
                }
                continue;
            }
            let wingtip = mount == RotorMount::Wingtip;
            let floor = if plan.n_lift + plan.n_tilt == 0 {
                semi * 0.5
            } else {
                0.0
            };
            let y_min = (y_edge + (1.0 + FUS_GAP) * rc)
                .max(fus_half + (1.0 + FUS_GAP) * rc)
                .max(floor);
            let y = if wingtip {
                y_min.max(semi * 0.98)
            } else {
                y_min
            };
            let (le, c, z) = at(y);
            for sg in [1.0f64, -1.0] {
                side_idx[usize::from(sg < 0.0)] += 1;
                out.cruise.push(propeller(
                    format!(
                        "{base} {}{}",
                        side_name(sg),
                        side_idx[usize::from(sg < 0.0)]
                    ),
                    [le + c + 0.2 * rc, sg * y, z],
                    rc,
                    g.blades,
                ));
            }
            y_edge = y_edge.max(y + rc);
        }
    }

    // Booms last: their length follows the rotors and pushers on them, widened to reach the pylons.
    for l in &lines {
        let (xa, xb) = boom_span(wing, l.y, l.x_a - 0.4 * l.r, l.x_b + 0.4 * l.r);
        out.bodies.push(boom(
            &format!("Boom ({})", if l.sg > 0.0 { "right" } else { "left" }),
            l.sg * l.y,
            xa,
            xb,
            l.r,
            l.z_boom,
        ));
        let py = pylons(wing, fus, l.sg, l.y, l.z_boom, xa, xb, l.r);
        if py.is_empty() {
            out.notes.push(format!(
                "Boom ({}): the boom axis is not above the wing, so it has no pylons.",
                if l.sg > 0.0 { "right" } else { "left" }
            ));
        }
        out.bodies.extend(py);
    }
    out
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Points on the circle of a disc (centre `c`, unit normal `n`, radius `r`).
fn ring(c: V3, n: V3, r: f64, k: usize) -> Vec<V3> {
    let h = if n[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let u = cross(n, h);
    let u = [u[0] / norm(u), u[1] / norm(u), u[2] / norm(u)];
    let v = cross(n, u);
    (0..k)
        .map(|i| {
            let t = 2.0 * std::f64::consts::PI * i as f64 / k as f64;
            let (s, co) = t.sin_cos();
            [
                c[0] + r * (co * u[0] + s * v[0]),
                c[1] + r * (co * u[1] + s * v[1]),
                c[2] + r * (co * u[2] + s * v[2]),
            ]
        })
        .collect()
}

/// Depth by which `a`'s circle pierces the disc `b` (m, positive), or `None`.
fn pierce(ra: &[V3], cb: V3, nb: V3, rb: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for i in 0..ra.len() {
        let (p, q) = (ra[i], ra[(i + 1) % ra.len()]);
        let (dp, dq) = (dot(sub(p, cb), nb), dot(sub(q, cb), nb));
        if dp * dq <= 0.0 && (dp - dq).abs() > 1e-12 {
            let t = dp / (dp - dq);
            let x = [
                p[0] + t * (q[0] - p[0]),
                p[1] + t * (q[1] - p[1]),
                p[2] + t * (q[2] - p[2]),
            ];
            let d = norm(sub(x, cb));
            if d < rb {
                best = Some(best.map_or(rb - d, |b: f64| b.max(rb - d)));
            }
        }
    }
    best
}

/// Gap between the edges of two discs (m): negative when they intersect. Parallel discs in different
/// planes (stacked) do not collide; their gap is the plane separation.
pub fn disc_gap(ca: V3, na: V3, ra: f64, cb: V3, nb: V3, rb: f64) -> f64 {
    let x = cross(na, nb);
    let d = sub(cb, ca);
    if norm(x) < 1e-6 {
        let dn = dot(d, na).abs();
        let s = (norm(d).powi(2) - dn * dn).max(0.0).sqrt();
        if dn > 0.02 * (ra + rb) {
            return dn;
        }
        return s - ra - rb;
    }
    let (a, b) = (ring(ca, na, ra, 96), ring(cb, nb, rb, 96));
    let pa = pierce(&a, cb, nb, rb);
    let pb = pierce(&b, ca, na, ra);
    if let Some(depth) = pa.into_iter().chain(pb).reduce(f64::max) {
        return -depth;
    }
    let mut m = f64::INFINITY;
    for p in &a {
        for q in &b {
            m = m.min(norm(sub(*p, *q)));
        }
    }
    m
}

/// Closest pair of discs among `rotors` with the thrust axes at hover (`cruise = false`, tilting rotors up,
/// cruise propellers forward) or in cruise (tilting rotors forward; lift rotors stowed in cruise are left
/// out: they are stopped bars, not discs). Returns `(gap, name a, name b)`.
pub fn min_rotor_gap(rotors: &[Rotor], cruise: bool) -> Option<(f64, String, String)> {
    let axis = |r: &Rotor| {
        if cruise && r.kind == RotorKind::Tilting {
            r.axis_cruise
        } else {
            r.axis_hover
        }
    };
    let mut best: Option<(f64, String, String)> = None;
    for i in 0..rotors.len() {
        for j in i + 1..rotors.len() {
            let (a, b) = (&rotors[i], &rotors[j]);
            if cruise && (a.stowed_in_cruise || b.stowed_in_cruise) {
                continue;
            }
            let g = disc_gap(a.hub, axis(a), a.radius, b.hub, axis(b), b.radius);
            if best.as_ref().is_none_or(|x| g < x.0) {
                best = Some((g, a.name.clone(), b.name.clone()));
            }
        }
    }
    best
}

/// Smallest gap (m) between a lifting rotor's hover disc and the wing planform; `None` without such a rotor.
/// Negative: the disc is over the wing. Tilting rotors on the tip nacelles are not counted.
pub fn lift_wing_gap(rotors: &[Rotor], wing: &Surface) -> Option<f64> {
    let semi = wing.semi_span();
    let mut best: Option<f64> = None;
    for r in rotors.iter().filter(|r| r.kind == RotorKind::Lift) {
        let k = 40;
        for i in 0..=k {
            let y = r.hub[1] - r.radius + 2.0 * r.radius * i as f64 / k as f64;
            let w = (r.radius * r.radius - (y - r.hub[1]).powi(2))
                .max(0.0)
                .sqrt();
            let ya = y.abs();
            if ya > semi {
                continue;
            }
            let le = wing.root_le[0] + wing.x_le_at(ya);
            let te = le + wing.chord_at(ya);
            let g = (le - (r.hub[0] + w)).max((r.hub[0] - w) - te);
            best = Some(best.map_or(g, |b: f64| b.min(g)));
        }
    }
    best
}

/// Lateral gap (m) from the fuselage side to the nearest hover disc edge of a lift or tilt rotor.
pub fn fuselage_gap(rotors: &[Rotor], fus_half: f64) -> Option<f64> {
    rotors
        .iter()
        .filter(|r| matches!(r.kind, RotorKind::Lift | RotorKind::Tilting))
        .map(|r| r.hub[1].abs() - r.radius - fus_half)
        .reduce(f64::min)
}

/// Report notes: counts and roles, disk loading, tilt range, spacing, tip speed.
pub fn notes(
    plan: &RotorPlan,
    rotors: &[Rotor],
    wing: &Surface,
    fus_half: f64,
    w0_n: f64,
) -> Vec<String> {
    let mut n = plan.notes.clone();
    let r = plan.radius();
    let area: f64 = rotors
        .iter()
        .filter(|x| matches!(x.kind, RotorKind::Lift | RotorKind::Tilting))
        .map(|x| x.disk_area())
        .sum();
    n.push(format!(
        "Rotors from rotorcraft data `{}`: {} lift, {} tilt, {} cruise; equal-radius lifting rotor radius {:.3} m (rotorcraft sizing).",
        plan.project.name, plan.n_lift, plan.n_tilt, plan.n_cruise, r,
    ));
    for g in &plan.groups {
        let how = match &g.source {
            RadiusSource::Given => "radius_m of the group".to_string(),
            RadiusSource::Sizing => "rotorcraft sizing".to_string(),
            RadiusSource::Raymer(kw) => format!(
                "Raymer Eq. 10.23 D = K_p P^0.25 from {kw:.1} kW cruise shaft power per propeller (rule of thumb; the rotorcraft data has no propeller diameter)"
            ),
            RadiusSource::Ratio => format!(
                "{:.0} % of the lifting rotor radius (fallback: no cruise power to size it from)",
                CRUISE_RADIUS_RATIO * 100.0
            ),
        };
        n.push(format!(
            "Group `{}` ({:?}, {} x, {} blades, mount {}{}): radius {:.3} m, {}.",
            g.name,
            g.role,
            g.count,
            g.blades,
            g.mount.name(),
            if g.stowed { ", stowed in cruise" } else { "" },
            g.radius,
            how
        ));
    }
    if plan.groups.iter().any(|g| g.stowed) {
        n.push("Lift rotors stowed in cruise are drawn as stopped bars and are left out of the cruise overlap check.".into());
    }
    if area > 0.0 {
        let dl = plan.sol.gross_weight_n / area;
        let dl_oml = w0_n / area;
        n.push(format!(
            "Disk loading {:.0} N/m2 at the rotorcraft gross weight ({:.0} kg) over {:.2} m2 of lifting disk; rotorcraft input {:.0} N/m2; {:.0} N/m2 at the OML takeoff mass.",
            dl,
            plan.sol.gross_mass_kg,
            area,
            plan.project.disk_loading,
            dl_oml
        ));
        if (dl / plan.project.disk_loading - 1.0).abs() > 0.05 {
            n.push(format!(
                "CHECK: disk loading {:.0} N/m2 differs from the rotorcraft input {:.0} N/m2 by more than 5 %: the rotor count of the groups does not match the lifting disk area.",
                dl, plan.project.disk_loading
            ));
        }
        if (w0_n / plan.sol.gross_weight_n - 1.0).abs() > 0.10 {
            n.push(format!(
                "CHECK: the OML takeoff mass {:.0} kg and the rotorcraft gross mass {:.0} kg differ by more than 10 %: the rotors are sized for the rotorcraft mass.",
                w0_n / G,
                plan.sol.gross_mass_kg
            ));
        }
    }
    if plan.n_tilt > 0 {
        n.push(format!(
            "Tilt rotors on tip nacelles, pivot on the nacelle axis about the y axis; tilt range {:.1} to {:.1} deg from the hover axis (conversion corridor).",
            plan.tilt_range[0], plan.tilt_range[1]
        ));
    }
    let tip = plan
        .project
        .rotors
        .iter()
        .map(|g| format!("{} {:.0} m/s", g.name, g.tip_speed))
        .collect::<Vec<_>>()
        .join(", ");
    n.push(format!("Tip speeds: {tip}."));
    for (label, cruise) in [("hover", false), ("cruise", true)] {
        if let Some((g, a, b)) = min_rotor_gap(rotors, cruise) {
            let ok = g > 0.0;
            n.push(format!(
                "Rotor spacing in {label} configuration: closest pair {a} and {b}, tip gap {:.3} m ({:.2} R){}.",
                g,
                g / r,
                if ok { "" } else { "; CHECK: the discs overlap" }
            ));
        }
    }
    if let Some(g) = fuselage_gap(rotors, fus_half) {
        n.push(format!(
            "Rotor tip to fuselage side: {:.3} m ({:.2} R){}.",
            g,
            g / r,
            if g > 0.0 {
                ""
            } else {
                "; CHECK: the disc overlaps the fuselage"
            }
        ));
    }
    if let Some(g) = lift_wing_gap(rotors, wing) {
        n.push(format!(
            "Lift rotor disc to wing planform: {:.3} m ({:.2} R){}.",
            g,
            g / r,
            if g > 0.0 {
                ""
            } else {
                "; CHECK: a lift disc is over the wing"
            }
        ));
    }
    n
}
