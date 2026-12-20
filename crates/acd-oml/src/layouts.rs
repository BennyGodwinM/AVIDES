//! Unconventional lifting-surface layouts: blended wing body, joined wing and box wing.
//!
//! `design.rs` calls into this module at a few points; everything layout specific lives here.
//!
//! Sources (books in the project library):
//! * Blended wing body: Torenbeek, *Advanced Aircraft Design* (2013), Sec. 5.5.3 (centre body of
//!   17 % thickness, section II tapering from 17 % to 15 %, outer wing 15 % / 13 % / 11 %, highly
//!   tapered central body with the aft spar as pressure bulkhead, overall aspect ratio of order 6);
//!   Raymer, *Aircraft Design: A Conceptual Approach* (6th ed.), Sec. 23.2 (BWB as a flying wing with a
//!   delta-shaped, cabin-sized centre body; fins at the tips for yaw control).
//! * Joined wing: Torenbeek (2013) Sec. 6.6 (front wing swept back, aft wing swept forward and
//!   rooted high on the vertical tail, tips joined with the aft tip just behind the front trailing
//!   edge, joint at or inboard of the front tip, gap/span 0.17 to 0.32); Wolkovitch patents there.
//! * Box wing: Raymer Sec. 23.9 (tandem wing, front low and rear high, vertical end plates
//!   joining the tips) and Sec. 12.6 (Prandtl biplane span efficiency, Eq. 12.50); Prandtl 1924
//!   "best wing system" gap/span about 0.15 to 0.20 (Torenbeek Fig. 6.15 gives 0.17 to 0.32).

use crate::inputs::WingPos;
use crate::model::*;
use crate::wing::{self, WingParams};
use acd_core::layout::LayoutKind;

/// Blended wing body: thickness ratios (Torenbeek 2013 Sec. 5.5.3).
const BWB_TC_ROOT: f64 = 0.18;
const BWB_TC_BODY_EDGE: f64 = 0.15;
const BWB_TC_TIP: f64 = 0.11;
/// Chord at the centre-body edge over the centreline chord (highly tapered centre body).
const BWB_CHORD_RATIO_EDGE: f64 = 0.30;
/// Tip chord over the chord at the centre-body edge (outer wing taper).
const BWB_CHORD_RATIO_TIP: f64 = 0.24;
/// Usable cabin height over the local airfoil thickness (skin, floor, structure).
const BWB_CABIN_HEIGHT_FRAC: f64 = 0.78;
/// Pod (cabin and bay) length over the centreline chord (aft spar is the pressure bulkhead).
const BWB_POD_LENGTH_FRAC: f64 = 0.88;
/// Body half-width as a fraction of the semi-span: search range around Torenbeek Sec. 5.5.3 (the
/// centre body is a third to two thirds of the semi-span).
const BWB_Y_BODY_FRAC: (f64, f64) = (0.25, 0.70);
/// Overall aspect ratio limits of a blended wing body (Torenbeek Table 5.2: about 5 to 7).
const BWB_AR_RANGE: (f64, f64) = (2.5, 7.0);

/// Box and joined wing: gap / span of the vertical separation at the roots.
pub const GAP_SPAN_RATIO: f64 = 0.17;
/// Span of the two-wing system over the span of a monoplane of the same area and aspect ratio.
/// A closed system has a higher span efficiency than a monoplane (Raymer Eq. 12.50 with Prandtl's
/// interference factor; Torenbeek Sec. 6.6: 1.05 to 1.10 for tip-joined wings), so the same induced
/// drag is reached on a shorter span. The factors are engineering choices, not book values.
const BOX_SPAN_FACTOR: f64 = 0.90;
const JOINED_SPAN_FACTOR: f64 = 0.95;
/// The front wing starts at 5 % to 45 % of the fuselage length for two-wing layouts.
const DUAL_X_RANGE: (f64, f64) = (0.05, 0.45);

pub fn is_dual(layout: LayoutKind) -> bool {
    matches!(layout, LayoutKind::JoinedWing | LayoutKind::BoxWing)
}

pub fn is_bwb(layout: LayoutKind) -> bool {
    layout == LayoutKind::BlendedWingBody
}

/// The blended wing body centre body is a mid-height lofted body.
pub fn default_wing_pos(layout: LayoutKind, pos: WingPos) -> WingPos {
    if is_bwb(layout) {
        WingPos::Mid
    } else {
        pos
    }
}

/// Wing-area-weighted parameters of the layout (aspect ratio of the lofted body).
pub fn adjust_wing_params(layout: LayoutKind, wp: &mut WingParams, user_ar: bool) {
    if is_bwb(layout) && !user_ar {
        wp.aspect_ratio = wp.aspect_ratio.clamp(BWB_AR_RANGE.0, BWB_AR_RANGE.1);
    }
}

/// Search range for the x of the (front) wing root leading edge, in metres.
pub fn xw_range(layout: LayoutKind, l: f64) -> Option<(f64, f64)> {
    if is_bwb(layout) {
        Some((-0.10 * l, 0.30 * l))
    } else if is_dual(layout) {
        Some((DUAL_X_RANGE.0 * l, DUAL_X_RANGE.1 * l))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn sec(
    y: f64,
    chord: f64,
    x_le: f64,
    z: f64,
    twist: f64,
    tc: f64,
    camber: f64,
    cp: f64,
) -> Section {
    Section {
        y,
        chord,
        x_le,
        z,
        twist,
        tc,
        camber,
        camber_pos: cp,
    }
}

// ----------------------------------------------------------------------------------------------
// Blended wing body
// ----------------------------------------------------------------------------------------------

/// Pod (cabin, bay and fuel) dimensions for the fuselage body inside the blended centre body.
#[derive(Clone, Copy, Debug)]
pub struct PodDims {
    pub len: f64,
    pub w: f64,
    pub h: f64,
    pub n: f64,
}

/// Planform of the blended wing body: centre body, then the outer wing.
#[derive(Clone, Debug)]
pub struct BwbPlan {
    pub pod: PodDims,
    pub semi: f64,
    pub aspect_ratio: f64,
    /// Half-width of the centre body (m).
    pub y_body: f64,
    pub c_root: f64,
    pub c_edge: f64,
    pub c_tip: f64,
    pub x_edge: f64,
    pub x_tip: f64,
    pub le_sweep_body_deg: f64,
    pub twist_deg: f64,
    pub camber: f64,
    pub camber_pos: f64,
    /// Gross pod volume needed (m3) and what the clamped width delivers.
    pub volume_needed: f64,
    pub volume_provided: f64,
}

/// Size the centre body. `pod_volume` is the gross volume (m3) of cabin, bay and fuselage fuel
/// that the payload and fuel call for; it fixes the bay width once the centre chord and thickness
/// are known (Torenbeek Sec. 5.5.3: the centre body holds cabin, hold and gear bays). The aspect
/// ratio starts at the class value and is lowered in steps of 0.25 (to 3.0) until the bay fits.
pub fn bwb_plan(wp: &WingParams, s_wing: f64, pod_volume: f64) -> BwbPlan {
    let mut ar = wp.aspect_ratio.clamp(BWB_AR_RANGE.0, BWB_AR_RANGE.1);
    loop {
        let p = bwb_plan_ar(wp, s_wing, pod_volume, ar);
        if p.volume_provided >= 0.999 * pod_volume || ar <= BWB_AR_RANGE.0 {
            return p;
        }
        ar = (ar - 0.25).max(BWB_AR_RANGE.0);
    }
}

fn bwb_plan_ar(wp: &WingParams, s_wing: f64, pod_volume: f64, ar: f64) -> BwbPlan {
    let semi = (s_wing * ar).sqrt() / 2.0;
    let (r1, rt) = (BWB_CHORD_RATIO_EDGE, BWB_CHORD_RATIO_TIP);
    // Planform area for a unit root chord, given the body half-width.
    let area_per_root =
        |y1: f64| -> f64 { 2.0 * (y1 * (1.0 + r1) / 2.0 + (semi - y1) * (r1 + r1 * rt) / 2.0) };
    let k_pod = superellipse_area(1.0, 1.0, 3.0);
    // Scan the body half-width (fraction of the semi-span) and keep the one that offers most pod
    // volume: the volume grows with the square of the centre chord and with the width, and the
    // chord falls as the body widens, so there is one best width.
    let mut best = (0.0, 0.0, 0.0, f64::NEG_INFINITY);
    let n_scan = 50;
    for i in 0..=n_scan {
        let f =
            BWB_Y_BODY_FRAC.0 + (BWB_Y_BODY_FRAC.1 - BWB_Y_BODY_FRAC.0) * i as f64 / n_scan as f64;
        let y1 = f * semi;
        let c0 = s_wing / area_per_root(y1);
        let v = (2.0 * y1 / 1.12)
            * (BWB_CABIN_HEIGHT_FRAC * BWB_TC_ROOT * c0)
            * k_pod
            * (BWB_POD_LENGTH_FRAC * c0);
        if v > best.3 {
            best = (y1, c0, 0.0, v);
        }
    }
    let (y1, c0) = (best.0, best.1);
    let h = BWB_CABIN_HEIGHT_FRAC * BWB_TC_ROOT * c0;
    let lp = BWB_POD_LENGTH_FRAC * c0;
    // Width the volume asks for; the pod cannot be wider than 1.78 x half-width of the body.
    let w = pod_volume / (lp * h * k_pod).max(1e-6);
    let w_max = 2.0 * y1 / 1.12;
    let w_used = w.min(w_max);
    let volume_provided = w_used * h * k_pod * lp;
    let c1 = r1 * c0;
    let ct = rt * c1;
    // Straight trailing edge across the centre body fixes its leading-edge sweep.
    let le = (((1.0 - r1) * c0 / y1).atan().to_degrees()).clamp(45.0, 70.0);
    let x_edge = y1 * le.to_radians().tan();
    let x_tip = x_edge + 0.25 * c1 - 0.25 * ct + (semi - y1) * wp.sweep_c4_deg.to_radians().tan();
    BwbPlan {
        pod: PodDims {
            len: lp,
            w: w_used,
            h,
            n: 3.0,
        },
        semi,
        aspect_ratio: ar,
        y_body: y1,
        c_root: c0,
        c_edge: c1,
        c_tip: ct,
        x_edge,
        x_tip,
        le_sweep_body_deg: le,
        twist_deg: wp.twist_deg,
        camber: wp.camber,
        camber_pos: wp.camber_pos,
        volume_needed: pod_volume,
        volume_provided,
    }
}

impl BwbPlan {
    /// Lofted wing: thick centre body, body edge, tip. Planform area is the sized wing area.
    pub fn wing(&self, root_le: V3) -> Surface {
        let cp = self.camber_pos;
        Surface {
            controls: Vec::new(),
            fillet_m: 0.0,
            yaw_deg: 0.0,
            profiles: Vec::new(),
            name: "Wing (blended wing body)".into(),
            role: SurfaceRole::Wing,
            root_le,
            symmetric: true,
            vertical: false,
            cant_deg: 0.0,
            incidence_deg: 0.0,
            sections: vec![
                // Centre section: symmetric (self-balancing, front loaded), 17 % thick.
                sec(0.0, self.c_root, 0.0, 0.0, 0.0, BWB_TC_ROOT, 0.0, cp),
                sec(
                    self.y_body,
                    self.c_edge,
                    self.x_edge,
                    0.0,
                    0.0,
                    BWB_TC_BODY_EDGE,
                    0.5 * self.camber,
                    cp,
                ),
                sec(
                    self.semi,
                    self.c_tip,
                    self.x_tip,
                    0.0,
                    self.twist_deg,
                    BWB_TC_TIP,
                    self.camber,
                    cp,
                ),
            ],
        }
    }

    pub fn notes(&self) -> Vec<String> {
        let mut n = vec![format!(
            "Blended wing body (Torenbeek 2013 Sec. 5.5.3, Raymer Sec. 23.2): centre chord {:.1} m, t/c {:.0} % at the centreline, {:.0} % at the body edge (y = {:.1} m, {:.0} % of the semi-span), {:.0} % at the tip; body leading edge swept {:.0} deg on a straight trailing edge; outer wing quarter-chord sweep {:.0} deg; fins at the tips.",
            self.c_root,
            BWB_TC_ROOT * 100.0,
            BWB_TC_BODY_EDGE * 100.0,
            self.y_body,
            100.0 * self.y_body / self.semi,
            BWB_TC_TIP * 100.0,
            self.le_sweep_body_deg,
            ((self.x_tip - self.x_edge - 0.25 * self.c_edge + 0.25 * self.c_tip)
                / (self.semi - self.y_body))
                .atan()
                .to_degrees(),
        )];
        n.push(format!(
            "BWB pod: {:.1} m long, {:.1} m wide, {:.2} m high from the cabin and bay volume ({:.0} m3); aspect ratio {:.2}.",
            self.pod.len, self.pod.w, self.pod.h, self.volume_needed, self.aspect_ratio
        ));
        if self.volume_provided < 0.999 * self.volume_needed {
            n.push(format!(
                "BWB centre body is too narrow for the requested volume ({:.0} of {:.0} m3 fits): the aspect ratio is already at its floor: lower the wing loading or the payload volume.",
                self.volume_provided, self.volume_needed
            ));
        }
        n
    }
}

// ----------------------------------------------------------------------------------------------
// Joined wing and box wing
// ----------------------------------------------------------------------------------------------

pub struct DualArgs<'a> {
    pub layout: LayoutKind,
    pub wp: &'a WingParams,
    pub s_front: f64,
    pub s_rear: f64,
    pub mach: f64,
    pub sref: f64,
    /// Fuselage length (m).
    pub l: f64,
    /// x of the front wing root leading edge (m).
    pub x_front: f64,
    /// z of the front wing root (low mounted).
    pub z_front: f64,
    /// Top of the fuselage near the rear wing (z, m).
    pub z_top_rear: f64,
    /// Fuselage cross-section height (m), for the fin base.
    pub fuse_h: f64,
    /// Vertical tail area required (m2).
    pub s_vt: f64,
}

pub struct DualWing {
    /// Front wing, rear wing, then fin or tip connectors.
    pub surfaces: Vec<Surface>,
    /// (a S / Sref, x_ac, kind) for the neutral point: front, rear.
    pub aero: Vec<(f64, f64, f64)>,
    pub notes: Vec<String>,
    pub gap: f64,
    pub span: f64,
}

pub fn dual_wing(a: &DualArgs) -> DualWing {
    let joined = a.layout == LayoutKind::JoinedWing;
    let wp = a.wp;
    let s_tot = a.s_front + a.s_rear;
    let k = if joined {
        JOINED_SPAN_FACTOR
    } else {
        BOX_SPAN_FACTOR
    };
    let b = k * (s_tot * wp.aspect_ratio).sqrt();
    let semi = 0.5 * b;
    let taper = wp.taper.clamp(0.25, 0.6);
    let tan_f = wp.sweep_c4_deg.max(5.0).to_radians().tan();
    let chords = |s: f64, taper: f64| -> (f64, f64) {
        let cr = s / (semi * (1.0 + taper));
        (cr, cr * taper)
    };
    let (cr_f, ct_f) = chords(a.s_front, taper);
    // Front wing: swept back, tip leading edge offset.
    let dx_ft = semi * tan_f + 0.25 * cr_f - 0.25 * ct_f;
    // Vertical position of the rear wing root: gap / span 0.17 (Prandtl, Torenbeek Fig. 6.15), but
    // never below the fuselage top.
    let gap0 = GAP_SPAN_RATIO * b;
    let cr_r_est = chords(a.s_rear, taper).0;
    let z_top_min = a.z_top_rear + 0.5 * wp.tc_mean * cr_r_est + 0.02 * a.l.min(10.0);
    let z_rear = (a.z_front + gap0).max(z_top_min);
    let gap = z_rear - a.z_front;
    let xf = a.x_front;
    let xf_max = DUAL_X_RANGE.1 * a.l;
    // Rear wing root position: as far aft as the fuselage allows (long arm, Raymer Sec. 23.9: front
    // and rear wings separated as far as possible).
    let (front, rear, extras, stagger_root, tip_stagger, sweep_r_deg);
    if joined {
        // Aft wing tip just behind the front wing trailing edge at the joint (Torenbeek Sec. 6.6).
        let x_join_le = xf + dx_ft + ct_f + 0.01 * ct_f;
        let cr_r_guess = chords(a.s_rear, taper).0;
        let d_sym = 1.8 * dx_ft + ct_f;
        let d_max = (0.97 * a.l - cr_r_guess - xf_max).max(0.3 * a.l);
        let d = d_sym.clamp(0.35 * a.l, 0.52 * a.l).min(d_max);
        let x_r = xf + d;
        // Aft wing: equal tip chord, root chord from the area.
        let ct_r = ct_f;
        let cr_r = (a.s_rear / semi - ct_r).max(1.2 * ct_r);
        let dx_rt = x_join_le - x_r;
        let z_join = a.z_front + 0.5 * gap;
        let mut f = Surface {
            controls: Vec::new(),
            fillet_m: 0.0,
            yaw_deg: 0.0,
            profiles: Vec::new(),
            name: "Front wing".into(),
            role: SurfaceRole::Wing,
            root_le: [xf, 0.0, a.z_front],
            symmetric: true,
            vertical: false,
            cant_deg: 0.0,
            incidence_deg: wp.incidence_deg,
            sections: vec![
                sec(
                    0.0,
                    cr_f,
                    0.0,
                    0.0,
                    0.0,
                    wp.tc_mean * 1.15,
                    wp.camber,
                    wp.camber_pos,
                ),
                sec(
                    semi,
                    ct_f,
                    dx_ft,
                    z_join - a.z_front,
                    wp.twist_deg,
                    wp.tc_mean * 0.85,
                    wp.camber,
                    wp.camber_pos,
                ),
            ],
        };
        f.incidence_deg = wp.incidence_deg;
        let mut r = Surface {
            controls: Vec::new(),
            fillet_m: 0.0,
            yaw_deg: 0.0,
            profiles: Vec::new(),
            name: "Rear wing".into(),
            role: SurfaceRole::RearWing,
            root_le: [x_r, 0.0, z_rear],
            symmetric: true,
            vertical: false,
            cant_deg: 0.0,
            incidence_deg: wp.incidence_deg - 1.0,
            sections: vec![
                sec(
                    0.0,
                    cr_r,
                    0.0,
                    0.0,
                    0.0,
                    wp.tc_mean * 1.0,
                    0.5 * wp.camber,
                    wp.camber_pos,
                ),
                // Wash-in at the aft tip (Torenbeek: front washed out, aft wash-in).
                sec(
                    semi,
                    ct_r,
                    dx_rt,
                    z_join - z_rear,
                    -0.5 * wp.twist_deg,
                    wp.tc_mean * 0.85,
                    0.5 * wp.camber,
                    wp.camber_pos,
                ),
            ],
        };
        r.incidence_deg = wp.incidence_deg - 1.0;
        // Single fin carrying the aft wing root (Torenbeek Fig. 6.13).
        let z_base = a.z_top_rear - 0.35 * a.fuse_h;
        let hf = (z_rear - z_base).max(0.3);
        let ar_fin = (hf * hf / a.s_vt.max(1e-3)).clamp(0.6, 6.0);
        let mut fin = wing::fin(
            "Fin",
            SurfaceRole::VerticalTail,
            a.s_vt.max(1e-3),
            ar_fin,
            0.6,
            25.0,
            0.09,
            [0.0; 3],
        );
        // The fin's own height follows from its area and aspect ratio; stretch to the aft root.
        let h_nom = fin.semi_span();
        if h_nom > 1e-6 {
            let s = hf / h_nom;
            for sc in fin.sections.iter_mut() {
                sc.y *= s;
                sc.chord /= s;
                sc.x_le *= s;
            }
        }
        let tip_x = fin.sections.last().unwrap().x_le;
        let ct_fin = fin.sections.last().unwrap().chord;
        fin.root_le = [x_r + 0.25 * cr_r - 0.25 * ct_fin - tip_x, 0.0, z_base];
        stagger_root = d;
        tip_stagger = dx_rt + x_r - (xf + dx_ft);
        sweep_r_deg = (-dx_rt / semi).atan().to_degrees();
        front = f;
        rear = r;
        extras = vec![fin];
    } else {
        // Box wing: both planar, front swept back, rear swept forward, tips linked by plates.
        let cr_r_est = chords(a.s_rear, taper).0;
        let d_max = (0.97 * a.l - cr_r_est - xf_max).max(0.3 * a.l);
        let d = (0.52 * a.l).min(d_max).max(0.3 * a.l);
        let x_r = xf + d;
        let (cr_r, ct_r) = chords(a.s_rear, taper);
        // Rear forward sweep: half of the front sweep, reduced until the tips keep at least 30 %
        // of the root stagger.
        let mut tf = tan_f;
        let mut tr = 0.5 * tan_f;
        let dx_rt_of = |tr: f64| -(semi * tr) + 0.25 * cr_r - 0.25 * ct_r;
        let tip_st = |tf: f64, tr: f64| -> f64 {
            d + dx_rt_of(tr) - (semi * tf + 0.25 * cr_f - 0.25 * ct_f)
        };
        let mut guard = 0;
        while tip_st(tf, tr) < 0.3 * d && guard < 60 {
            tf *= 0.92;
            tr *= 0.92;
            guard += 1;
        }
        let dx_ft_b = semi * tf + 0.25 * cr_f - 0.25 * ct_f;
        let dx_rt = dx_rt_of(tr);
        let f = Surface {
            controls: Vec::new(),
            fillet_m: 0.0,
            yaw_deg: 0.0,
            profiles: Vec::new(),
            name: "Front wing".into(),
            role: SurfaceRole::Wing,
            root_le: [xf, 0.0, a.z_front],
            symmetric: true,
            vertical: false,
            cant_deg: 0.0,
            incidence_deg: wp.incidence_deg,
            sections: vec![
                sec(
                    0.0,
                    cr_f,
                    0.0,
                    0.0,
                    0.0,
                    wp.tc_mean * 1.15,
                    wp.camber,
                    wp.camber_pos,
                ),
                sec(
                    semi,
                    ct_f,
                    dx_ft_b,
                    0.0,
                    wp.twist_deg,
                    wp.tc_mean * 0.85,
                    wp.camber,
                    wp.camber_pos,
                ),
            ],
        };
        let r = Surface {
            controls: Vec::new(),
            fillet_m: 0.0,
            yaw_deg: 0.0,
            profiles: Vec::new(),
            name: "Rear wing".into(),
            role: SurfaceRole::RearWing,
            root_le: [x_r, 0.0, z_rear],
            symmetric: true,
            vertical: false,
            cant_deg: 0.0,
            incidence_deg: wp.incidence_deg - 1.0,
            sections: vec![
                sec(
                    0.0,
                    cr_r,
                    0.0,
                    0.0,
                    0.0,
                    wp.tc_mean * 1.15,
                    0.5 * wp.camber,
                    wp.camber_pos,
                ),
                sec(
                    semi,
                    ct_r,
                    dx_rt,
                    0.0,
                    -0.5 * wp.twist_deg,
                    wp.tc_mean * 0.85,
                    0.5 * wp.camber,
                    wp.camber_pos,
                ),
            ],
        };
        // Tip connectors: vertical plates from the front tip to the rear tip.
        let tip_stag = tip_st(tf, tr);
        let mut conns = Vec::new();
        for (i, sg) in [1.0f64, -1.0].iter().enumerate() {
            conns.push(Surface {
                controls: Vec::new(),
                fillet_m: 0.0,
                yaw_deg: 0.0,
                profiles: Vec::new(),
                name: if i == 0 {
                    "Tip connector (right)".into()
                } else {
                    "Tip connector (left)".into()
                },
                role: SurfaceRole::VerticalTail,
                root_le: [xf + dx_ft_b, sg * semi, a.z_front],
                symmetric: false,
                vertical: true,
                cant_deg: 0.0,
                incidence_deg: 0.0,
                sections: vec![
                    sec(0.0, ct_f, 0.0, 0.0, 0.0, 0.10, 0.0, 0.4),
                    sec(gap, ct_r, tip_stag, 0.0, 0.0, 0.10, 0.0, 0.4),
                ],
            });
        }
        stagger_root = d;
        tip_stagger = tip_stag;
        sweep_r_deg = tr.atan().to_degrees();
        front = f;
        rear = r;
        extras = conns;
    }
    // Lift-curve slopes for the neutral point. The aft wing sits in the downwash of the front wing;
    // with the aft wing high the downwash at it is reduced (Raymer Sec. 23.9).
    let m = a.mach.min(0.85);
    let a_f = wing::cl_alpha(front.aspect_ratio(), m, front.sweep_deg_at(0.25));
    let a_r = wing::cl_alpha(rear.aspect_ratio(), m, rear.sweep_deg_at(0.25));
    let eps = 2.0 * a_f / (std::f64::consts::PI * front.aspect_ratio().max(1.0));
    let down = (1.0 - 0.6 * eps).clamp(0.5, 1.0);
    let aero = vec![
        (a_f * front.area() / a.sref, front.x_ac(), 0.0),
        (a_r * down * rear.area() / a.sref, rear.x_ac(), 2.0),
    ];
    let mut notes = Vec::new();
    if joined {
        notes.push(format!(
            "Joined wing (Torenbeek 2013 Sec. 6.6): front wing low and swept back {:.0} deg, aft wing high and swept forward {:.0} deg on a {:.1} m fin, tips joined at y = {:.1} m with the aft tip just behind the front trailing edge; root separation {:.1} m, gap {:.1} m (gap/span {:.2}); span {:.1} m (monoplane span x {:.2}), each wing carries {:.0} % of the area.",
            front.sweep_deg_at(0.25),
            sweep_r_deg,
            extras[0].semi_span(),
            semi,
            stagger_root,
            gap,
            gap / b,
            b,
            JOINED_SPAN_FACTOR,
            100.0 * a.s_front / s_tot,
        ));
    } else {
        let conn_area: f64 = extras.iter().map(|s| s.area()).sum();
        notes.push(format!(
            "Box wing (Raymer Sec. 23.9, Prandtl best wing system): front wing low and swept back {:.0} deg, rear wing high and swept forward {:.0} deg, vertical tip connectors; root stagger {:.1} m, tip stagger {:.1} m, gap {:.1} m (gap/span {:.2}, target 0.15 to 0.20); span {:.1} m (monoplane span x {:.2}).",
            front.sweep_deg_at(0.25),
            sweep_r_deg,
            stagger_root,
            tip_stagger,
            gap,
            gap / b,
            b,
            BOX_SPAN_FACTOR,
        ));
        notes.push(format!(
            "Tip connectors total {:.1} m2 against {:.1} m2 of vertical tail needed: {}.",
            conn_area,
            a.s_vt,
            if conn_area >= a.s_vt {
                "they supply the directional stability, no central fin"
            } else {
                "directional stability is short; enlarge the connectors or add a fin"
            }
        ));
    }
    if gap / b > 0.20 {
        notes.push(format!(
            "Gap/span {:.2} exceeds 0.20 because the aft wing must clear the fuselage top.",
            gap / b
        ));
    }
    let mut surfaces = vec![front, rear];
    surfaces.extend(extras);
    DualWing {
        surfaces,
        aero,
        notes,
        gap,
        span: b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> WingParams {
        WingParams {
            area: 158.7,
            sweep_le_deg: 35.0,
            cl_design_section: 0.5,
            mdd: 0.82,
            notes: Vec::new(),
            aspect_ratio: 7.0,
            taper: 0.3,
            sweep_c4_deg: 33.0,
            tc_mean: 0.11,
            twist_deg: -3.0,
            dihedral_deg: 0.0,
            camber: 0.02,
            camber_pos: 0.4,
            incidence_deg: 0.0,
        }
    }

    #[test]
    fn bwb_plan_fits_the_required_volume() {
        // 160 m2 wing, 320 m3 of cabin and bay: the transport example.
        let p = bwb_plan(&params(), 158.7, 320.0);
        assert!(p.volume_provided >= 0.999 * p.volume_needed, "{p:?}");
        assert!(p.aspect_ratio >= BWB_AR_RANGE.0 && p.aspect_ratio <= BWB_AR_RANGE.1);
        assert!(p.pod.w <= 2.0 * p.y_body / 1.12 + 1e-9);
    }

    #[test]
    fn bwb_plan_reports_a_shortfall() {
        let p = bwb_plan(&params(), 40.0, 400.0);
        assert!(p.volume_provided < 0.9 * p.volume_needed);
        assert!(p.notes().iter().any(|n| n.contains("too narrow")));
    }
}
