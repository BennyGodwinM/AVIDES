//! Wing and tail planform selection.
//!
//! Sources: Raymer, *Aircraft Design: A Conceptual Approach* 6th ed., ch. 4 (planform, Table 4.2
//! dihedral) and ch. 6 (tail volume coefficients, Eqs. 6.28 and 6.29, Table 6.4); Torenbeek 2013
//! ch. 10 (Korn drag-divergence relation, taper from sweep); Roskam Part II. Where a rule of
//! thumb is not from those books it says so.

use crate::airfoil;
use crate::inputs::*;
use crate::model::*;

#[derive(Clone, Debug)]
pub struct WingParams {
    pub area: f64,
    pub aspect_ratio: f64,
    pub taper: f64,
    pub sweep_c4_deg: f64,
    pub sweep_le_deg: f64,
    pub tc_mean: f64,
    pub twist_deg: f64,
    pub dihedral_deg: f64,
    pub incidence_deg: f64,
    pub camber: f64,
    pub camber_pos: f64,
    pub cl_design_section: f64,
    pub mdd: f64,
    pub notes: Vec<String>,
}

/// Korn equation: drag-divergence Mach number (Torenbeek 2013, ch. 10; Mason). `kappa` 0.87 for
/// conventional sections, 0.95 for supercritical.
pub fn korn_mdd(sweep_deg: f64, tc: f64, cl: f64, kappa: f64) -> f64 {
    let c = sweep_deg.to_radians().cos();
    kappa / c - tc / (c * c) - cl / (10.0 * c.powi(3))
}

/// Taper ratio from quarter-chord sweep, `0.2 (2 - sweep)` (Torenbeek; Raymer Fig. 4.24 trend).
pub fn taper_from_sweep(sweep_c4_deg: f64) -> f64 {
    (0.2 * (2.0 - sweep_c4_deg.to_radians())).clamp(0.15, 0.5)
}

/// `tan(le) = tan(c4) + (1 - taper) / (AR (1 + taper))`.
pub fn le_sweep_from_c4(c4_deg: f64, ar: f64, taper: f64) -> f64 {
    (c4_deg.to_radians().tan() + (1.0 - taper) / (ar * (1.0 + taper)))
        .atan()
        .to_degrees()
}
pub fn c4_sweep_from_le(le_deg: f64, ar: f64, taper: f64) -> f64 {
    (le_deg.to_radians().tan() - (1.0 - taper) / (ar * (1.0 + taper)))
        .atan()
        .to_degrees()
}

pub fn select(inp: &OmlInputs, wing_area: f64, wing_pos: WingPos) -> WingParams {
    let o = &inp.overrides;
    let mut notes = Vec::new();
    let ar = o.aspect_ratio.unwrap_or_else(|| inp.class.aspect_ratio());
    let m = inp.mach;
    let mm = inp.mach_max;
    // Thickness: thin for supersonic, class default otherwise (trimmed by the Korn check below).
    let mut tc = o.tc.unwrap_or(if mm >= 1.6 {
        0.04
    } else if mm >= 1.2 {
        0.05
    } else if m >= 0.85 {
        0.10
    } else if m >= 0.7 {
        0.11
    } else if inp.class.is_uav() {
        0.13
    } else {
        0.13
    });
    let cl_wing = inp.cruise_cl;
    let (mut sweep_c4, mut taper);
    if let Some(s) = o.sweep_deg {
        sweep_c4 = s;
        taper = o.taper.unwrap_or_else(|| taper_from_sweep(s));
        notes.push(format!("Sweep {s:.1} deg set by the designer."));
    } else if mm >= 1.2 {
        // Supersonic: leading-edge sweep from the Mach angle. 0.75 (90 - mu) is a rule of thumb
        // fitted to F-16, F-22 and Eurofighter (not from the textbooks); capped at 60 deg.
        let mu = (1.0 / mm).asin().to_degrees();
        let le = (0.75 * (90.0 - mu)).clamp(25.0, 60.0);
        taper = o.taper.unwrap_or(0.2);
        for _ in 0..4 {
            sweep_c4 = c4_sweep_from_le(le, ar, taper);
            taper = o.taper.unwrap_or_else(|| taper_from_sweep(sweep_c4));
        }
        sweep_c4 = c4_sweep_from_le(le, ar, taper);
        notes.push(format!(
            "Supersonic design (Mmax {mm:.2}): leading-edge sweep {le:.0} deg from 0.75 (90 deg - Mach angle {mu:.0} deg)."
        ));
    } else if m >= 0.6 {
        // Smallest sweep whose Korn drag-divergence Mach number clears the cruise Mach by 0.02.
        let need = m + 0.02;
        sweep_c4 = 0.0;
        while korn_mdd(sweep_c4, tc, cl_wing, 0.87) < need && sweep_c4 < 45.0 {
            sweep_c4 += 0.5;
        }
        taper = o.taper.unwrap_or_else(|| taper_from_sweep(sweep_c4));
        notes.push(format!(
            "Subsonic sweep {sweep_c4:.1} deg: smallest value that puts the Korn drag-divergence Mach (kappa 0.87, t/c {tc:.3}, CL {cl_wing:.2}) at {need:.2}."
        ));
    } else {
        sweep_c4 = 0.0;
        taper = o.taper.unwrap_or(0.45);
        notes.push("Low-speed design: unswept wing, taper about 0.4-0.5 (Raymer 4.3).".into());
    }
    if let Some(t) = o.taper {
        taper = t;
    }
    let mdd = korn_mdd(sweep_c4, tc, cl_wing, 0.87);
    if o.tc.is_none() && m >= 0.6 && mm < 1.2 && mdd > m + 0.12 && tc < 0.14 {
        // Plenty of margin: thicker is lighter. Raise t/c until the margin is used.
        while tc < 0.14 && korn_mdd(sweep_c4, tc + 0.005, cl_wing, 0.87) >= m + 0.04 {
            tc += 0.005;
        }
    }
    let mdd = korn_mdd(sweep_c4, tc, cl_wing, 0.87);
    let sweep_le = le_sweep_from_c4(sweep_c4, ar, taper);
    let twist = o.twist_deg.unwrap_or(if inp.class.is_fighter_like() {
        -1.0
    } else if inp.layout == acd_core::layout::LayoutKind::FlyingWing {
        -4.0
    } else {
        -3.0
    });
    let swept_sub = sweep_c4 > 10.0 && mm < 1.2;
    let dih = o.dihedral_deg.unwrap_or(if mm >= 1.2 {
        // Raymer Table 4.2, supersonic swept: 0..5 low, -5..0 mid and high.
        match wing_pos {
            WingPos::Low => 2.5,
            _ => -2.5,
        }
    } else if swept_sub {
        // Subsonic swept: 3..7 low, -2..2 mid, -5..-2 high.
        match wing_pos {
            WingPos::Low => 5.0,
            WingPos::Mid => 0.0,
            WingPos::High | WingPos::Shoulder | WingPos::Parasol => -3.5,
        }
    } else {
        // Unswept civil: 5..7 low, 0..2 high (mid interpolated).
        match wing_pos {
            WingPos::Low => 6.0,
            WingPos::Mid => 3.0,
            WingPos::High | WingPos::Shoulder | WingPos::Parasol => 1.0,
        }
    });
    // Section design lift coefficient: wing CL over cos^2 sweep (simple sweep theory).
    let cl_sec = (cl_wing / sweep_c4.to_radians().cos().powi(2)).clamp(0.0, 1.2);
    let (camber, camber_pos) = if mm >= 1.2 {
        (0.0, 0.4) // symmetric thin section for supersonic flight
    } else {
        airfoil::camber_for_cl(cl_sec)
    };
    let incidence = if inp.class.is_fighter_like() {
        0.0
    } else {
        2.0
    };
    notes.push(format!(
        "Section: {} mean (root {:.3}, tip {:.3}), design section cl {cl_sec:.2}.",
        airfoil::designation(tc, camber, camber_pos),
        tc * 1.15,
        tc * 0.85
    ));
    WingParams {
        area: wing_area,
        aspect_ratio: ar,
        taper,
        sweep_c4_deg: sweep_c4,
        sweep_le_deg: sweep_le,
        tc_mean: tc,
        twist_deg: twist,
        dihedral_deg: dih,
        incidence_deg: incidence,
        camber,
        camber_pos,
        cl_design_section: cl_sec,
        mdd,
        notes,
    }
}

/// A trapezoidal surface with root leading edge at `root_le`.
#[allow(clippy::too_many_arguments)]
pub fn trapezoid(
    name: &str,
    role: SurfaceRole,
    area: f64,
    ar: f64,
    taper: f64,
    sweep_c4_deg: f64,
    tc: f64,
    twist: f64,
    dihedral_deg: f64,
    camber: f64,
    camber_pos: f64,
    root_le: V3,
) -> Surface {
    let semi = (area * ar).sqrt() / 2.0;
    let cr = 2.0 * area / (2.0 * semi * (1.0 + taper));
    let ct = cr * taper;
    let x_tip = semi * sweep_c4_deg.to_radians().tan() + 0.25 * cr - 0.25 * ct;
    let sec = |y: f64, chord: f64, x_le: f64, tw: f64, t: f64| Section {
        y,
        chord,
        x_le,
        z: y * dihedral_deg.to_radians().tan(),
        twist: tw,
        tc: t,
        camber,
        camber_pos,
    };
    Surface {
        controls: Vec::new(),
        fillet_m: 0.0,
        yaw_deg: 0.0,
        profiles: Vec::new(),
        name: name.into(),
        role,
        root_le,
        symmetric: true,
        vertical: false,
        cant_deg: 0.0,
        incidence_deg: 0.0,
        sections: vec![
            sec(0.0, cr, 0.0, 0.0, tc * 1.15),
            sec(semi, ct, x_tip, twist, tc * 0.85),
        ],
    }
}

/// A single vertical fin of area `area` (one side only, not mirrored).
pub fn fin(
    name: &str,
    role: SurfaceRole,
    area: f64,
    ar: f64,
    taper: f64,
    sweep_c4_deg: f64,
    tc: f64,
    root_le: V3,
) -> Surface {
    let h = (area * ar).sqrt();
    let cr = 2.0 * area / (h * (1.0 + taper));
    let ct = cr * taper;
    let x_tip = h * sweep_c4_deg.to_radians().tan() + 0.25 * cr - 0.25 * ct;
    let sec = |y: f64, chord: f64, x_le: f64, t: f64| Section {
        y,
        chord,
        x_le,
        z: 0.0,
        twist: 0.0,
        tc: t,
        camber: 0.0,
        camber_pos: 0.4,
    };
    Surface {
        controls: Vec::new(),
        fillet_m: 0.0,
        yaw_deg: 0.0,
        profiles: Vec::new(),
        name: name.into(),
        role,
        root_le,
        symmetric: false,
        vertical: true,
        cant_deg: 0.0,
        incidence_deg: 0.0,
        sections: vec![sec(0.0, cr, 0.0, tc), sec(h, ct, x_tip, tc)],
    }
}

/// Lift-curve slope (per rad) of a surface: Helmbold / Raymer Eq. 12.6 with `eta` 0.95.
pub fn cl_alpha(ar: f64, mach: f64, sweep_maxt_deg: f64) -> f64 {
    let beta2 = (1.0 - mach * mach).max(0.01);
    let eta = 0.95;
    let t = sweep_maxt_deg.to_radians().tan();
    2.0 * std::f64::consts::PI * ar
        / (2.0 + (4.0 + (ar * ar * beta2 / (eta * eta)) * (1.0 + t * t / beta2)).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn korn_a320_like() {
        // Typical transport: 25 deg sweep, t/c 0.11, CL 0.5 -> Mdd about 0.85.
        let m = korn_mdd(25.0, 0.11, 0.5, 0.87);
        assert!((m - 0.80).abs() < 0.06, "{m}");
    }
    #[test]
    fn sweep_roundtrip() {
        let le = le_sweep_from_c4(30.0, 9.0, 0.3);
        assert!((c4_sweep_from_le(le, 9.0, 0.3) - 30.0).abs() < 1e-9);
    }
    #[test]
    fn trapezoid_area_and_ar() {
        let s = trapezoid(
            "w",
            SurfaceRole::Wing,
            30.0,
            8.0,
            0.4,
            10.0,
            0.12,
            -2.0,
            3.0,
            0.02,
            0.4,
            [0.0; 3],
        );
        assert!((s.area() - 30.0).abs() < 1e-9);
        assert!((s.aspect_ratio() - 8.0).abs() < 1e-9);
        assert!((s.sweep_deg_at(0.25) - 10.0).abs() < 1e-6);
    }
    #[test]
    fn helmbold_unit_ar() {
        // Low aspect ratio flat plate: slope near (pi/2) AR.
        let a = cl_alpha(0.5, 0.0, 0.0);
        assert!((a - std::f64::consts::FRAC_PI_2 * 0.5).abs() < 0.15, "{a}");
    }
}
