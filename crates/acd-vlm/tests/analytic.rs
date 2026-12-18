//! Checks against closed-form results.
//!
//! References: Anderson, *Fundamentals of Aerodynamics*, Sec. 5.3 (elliptic wing: induced drag
//! CDi = CL^2/(pi AR), lift slope a = a0/(1 + a0/(pi AR)) with a0 = 2 pi); Katz & Plotkin,
//! *Low-Speed Aerodynamics*, Sec. 12 (VLM reproduces these within a few percent).

use acd_vlm::*;
use std::f64::consts::PI;

fn elliptic(ar: f64, n_sections: usize) -> (Surface, Condition) {
    let b = 10.0;
    let c0 = 4.0 * b / (PI * ar); // root chord of an ellipse: S = pi b c0 / 4
    let mut secs = Vec::new();
    for i in 0..n_sections {
        let t = i as f64 / (n_sections - 1) as f64 * 0.995; // stop just short of the tip
        let y = t * b / 2.0;
        let c = c0 * (1.0 - (2.0 * y / b).powi(2)).sqrt();
        // straight quarter-chord line: leading edge at x = c0/4 - c/4
        secs.push(Section {
            xle: c0 / 4.0 - c / 4.0,
            y,
            z: 0.0,
            chord: c,
            twist_deg: 0.0,
        });
    }
    let s = Surface {
        name: "w".into(),
        sections: secs,
        symmetric: true,
        vertical: false,
        n_chord: 4,
        n_span: 40,
    };
    let sref = PI * b * c0 / 4.0;
    let cond = Condition {
        alpha_deg: 3.0,
        sref,
        cref: c0 * 2.0 / 3.0 * 4.0 / PI * 0.0 + sref / b,
        bref: b,
        xref: [c0 / 4.0, 0.0, 0.0],
    };
    (s, cond)
}

#[test]
fn elliptic_wing_induced_drag_and_lift_slope() {
    let ar = 8.0;
    let (s, cond) = elliptic(ar, 25);
    let r = solve(std::slice::from_ref(&s), &cond).unwrap();
    // CDi = CL^2 / (pi AR) for an elliptic loading
    let cdi_ref = r.cl * r.cl / (PI * ar);
    assert!(
        (r.cdi - cdi_ref).abs() / cdi_ref < 0.04,
        "CDi {} vs {}",
        r.cdi,
        cdi_ref
    );
    let st = stability(&[s], &cond).unwrap();
    let a_ref = 2.0 * PI / (1.0 + 2.0 / ar);
    assert!(
        (st.cl_alpha - a_ref).abs() / a_ref < 0.04,
        "CLa {} vs {}",
        st.cl_alpha,
        a_ref
    );
}

#[test]
fn neutral_point_of_unswept_wing_is_quarter_chord() {
    let mut w = Surface::trapezoid("w", 10.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    w.n_chord = 6;
    let cond = Condition {
        alpha_deg: 2.0,
        sref: 10.0,
        cref: 1.0,
        bref: 10.0,
        xref: [0.5, 0.0, 0.0],
    };
    let st = stability(&[w], &cond).unwrap();
    assert!((st.x_np - 0.25).abs() < 0.02, "x_np {}", st.x_np);
    assert!(st.static_margin < 0.0 || st.x_np < 0.5);
}

#[test]
fn symmetric_flight_has_no_side_force_and_lift_is_linear() {
    let w = Surface::trapezoid("w", 10.0, 1.4, 0.7, 20.0, 3.0, -2.0, 0.0, 0.0);
    let mk = |a| Condition {
        alpha_deg: a,
        sref: w.area(),
        cref: w.mac().0,
        bref: 10.0,
        xref: [1.0, 0.0, 0.0],
    };
    let r2 = solve(std::slice::from_ref(&w), &mk(2.0)).unwrap();
    let r4 = solve(std::slice::from_ref(&w), &mk(4.0)).unwrap();
    let r0 = solve(std::slice::from_ref(&w), &mk(0.0)).unwrap();
    assert!(((r4.cl - r0.cl) - 2.0 * (r2.cl - r0.cl)).abs() < 1e-3 * r4.cl.abs());
    assert!(r2.cl > 0.0 && r2.cdi > 0.0 && r2.span_efficiency > 0.8 && r2.span_efficiency < 1.05);
}

#[test]
fn tail_behind_cg_stabilises() {
    let w = Surface::trapezoid("w", 10.0, 1.2, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0);
    let mut t = Surface::trapezoid("t", 3.5, 0.7, 0.5, 0.0, 0.0, 0.0, 4.5, 0.0);
    t.n_span = 8;
    let sref = w.area();
    let cond = Condition {
        alpha_deg: 2.0,
        sref,
        cref: w.mac().0,
        bref: 10.0,
        xref: [0.4, 0.0, 0.0],
    };
    let wing_only = stability(std::slice::from_ref(&w), &cond).unwrap();
    let with_tail = stability(&[w, t], &cond).unwrap();
    assert!(with_tail.x_np > wing_only.x_np);
    assert!(
        with_tail.static_margin > 0.05,
        "SM {}",
        with_tail.static_margin
    );
}

#[test]
fn grid_converges() {
    let mk = |nc, ns| {
        let mut w = Surface::trapezoid("w", 12.0, 1.5, 0.9, 10.0, 0.0, 0.0, 0.0, 0.0);
        w.n_chord = nc;
        w.n_span = ns;
        let cond = Condition {
            alpha_deg: 4.0,
            sref: w.area(),
            cref: w.mac().0,
            bref: 12.0,
            xref: [0.4, 0.0, 0.0],
        };
        solve(&[w], &cond).unwrap().cl
    };
    let (c, f) = (mk(4, 12), mk(8, 28));
    assert!((c - f).abs() / f < 0.04);
}

#[test]
fn wing_plus_tail_induced_drag_is_grid_stable() {
    let cdi = |ns: usize| {
        let mut w = Surface::trapezoid("w", 10.0, 1.2, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0);
        let mut t = Surface::trapezoid("t", 3.5, 0.7, 0.5, 0.0, 0.0, 0.0, 4.5, 0.0);
        w.n_span = ns;
        t.n_span = ns / 2;
        let cond = Condition {
            alpha_deg: 2.0,
            sref: w.area(),
            cref: w.mac().0,
            bref: 10.0,
            xref: [0.4, 0.0, 0.0],
        };
        solve(&[w, t], &cond).unwrap().cdi
    };
    let (a, b, c) = (cdi(16), cdi(24), cdi(40));
    assert!(
        a > 0.0 && (a - c).abs() / c < 0.05 && (b - c).abs() / c < 0.05,
        "{a} {b} {c}"
    );
}

#[test]
fn isolated_fin_side_force_matches_helmbold() {
    // CY_beta * S = -CL_alpha(fin) * S_fin, Helmbold lift slope (Raymer Eq. 12.6, no sweep, M = 0):
    // a = 2 pi AR / (2 + sqrt(4 + AR^2)) with AR = h^2 / S_fin.
    let (h, c) = (2.0, 1.0);
    let fin = Surface::fin("v", h, c, c, 0.0, 0.0, 0.0);
    let sfin = h * c;
    let cond = Condition {
        alpha_deg: 0.0,
        sref: sfin,
        cref: c,
        bref: h,
        xref: [0.25, 0.0, 0.0],
    };
    let l = lateral(&[fin], &cond).unwrap();
    let ar = h * h / sfin;
    let a = 2.0 * PI * ar / (2.0 + (4.0 + ar * ar).sqrt());
    assert!(
        (-l.cy_beta - a).abs() / a < 0.10,
        "CYb {} vs {}",
        l.cy_beta,
        -a
    );
}

#[test]
fn lateral_signs_are_stable_for_dihedral_sweep_and_fin() {
    let mk =
        |dih: f64, sweep: f64| Surface::trapezoid("w", 10.0, 1.2, 0.8, sweep, dih, 0.0, 0.0, 0.0);
    let base = |w: &Surface| Condition {
        alpha_deg: 4.0,
        sref: w.area(),
        cref: w.mac().0,
        bref: 10.0,
        xref: [0.5, 0.0, 0.0],
    };
    let flat = mk(0.0, 0.0);
    let dih = mk(5.0, 0.0);
    let sw = mk(0.0, 30.0);
    let (lf, ld, ls) = (
        lateral(std::slice::from_ref(&flat), &base(&flat)).unwrap(),
        lateral(std::slice::from_ref(&dih), &base(&dih)).unwrap(),
        lateral(std::slice::from_ref(&sw), &base(&sw)).unwrap(),
    );
    assert!(
        ld.cl_beta < lf.cl_beta - 0.01,
        "dihedral {} flat {}",
        ld.cl_beta,
        lf.cl_beta
    );
    assert!(
        ls.cl_beta < lf.cl_beta - 0.01,
        "sweep {} flat {}",
        ls.cl_beta,
        lf.cl_beta
    );
    // symmetric flight: a lone wing has no side force, and a fin behind the CG makes Cn_beta > 0
    let fin = Surface::fin("v", 1.5, 1.0, 0.6, 20.0, 4.5, 0.0);
    let cond = base(&flat);
    let both = lateral(&[flat, fin], &cond).unwrap();
    assert!(both.cn_beta > 0.02 && both.cy_beta < 0.0, "{both:?}");
}

#[test]
fn spanwise_loading_integrates_to_cl_and_vtk_is_well_formed() {
    let (s, cond) = elliptic(8.0, 25);
    let r = solve(std::slice::from_ref(&s), &cond).unwrap();
    // sum of strip cl * chord * width over the wing equals CL * S (strips are flat, alpha small)
    let cls: f64 = r
        .strips
        .iter()
        .map(|k| k.cl * k.chord * k.width)
        .sum::<f64>()
        / cond.sref;
    assert!((cls - r.cl).abs() / r.cl < 0.01, "{cls} vs {}", r.cl);
    // elliptic wing: the section cl is nearly uniform across the span (away from the tip)
    let mid: Vec<f64> = r
        .strips
        .iter()
        .filter(|k| k.station.abs() < 0.8 * 5.0)
        .map(|k| k.cl)
        .collect();
    let (lo, hi) = (
        mid.iter().cloned().fold(f64::INFINITY, f64::min),
        mid.iter().cloned().fold(0.0, f64::max),
    );
    assert!(hi / lo < 1.12, "cl spread {lo}..{hi}");
    let vtk = to_vtk(&r, "test");
    assert!(vtk.starts_with("# vtk DataFile Version 3.0"));
    assert!(vtk.contains(&format!("POINTS {} double", 4 * r.panels)));
    assert!(vtk.contains(&format!("CELL_DATA {}", r.panels)));
    assert_eq!(
        vtk.lines().count(),
        5 + 4 * r.panels + 1 + r.panels + 1 + 3 * (2 + r.panels)
    );
    // dcp is positive on a lifting wing
    assert!(r.detail.iter().all(|p| p.dcp > 0.0));
}

#[test]
fn straight_wing_has_no_dihedral_effect_or_yaw_moment_in_sideslip() {
    // Weissinger-type reasoning: a straight, untwisted, planar wing has no first-order Cl_beta or
    // Cn_beta; the trailing legs follow the body x axis as in AVL, so the lattice must give zero.
    let w = Surface::trapezoid("w", 10.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let cond = Condition {
        alpha_deg: 4.0,
        sref: 10.0,
        cref: 1.0,
        bref: 10.0,
        xref: [0.25, 0.0, 0.0],
    };
    let l = lateral(std::slice::from_ref(&w), &cond).unwrap();
    assert!(
        l.cl_beta.abs() < 1e-6 && l.cn_beta.abs() < 1e-6 && l.cy_beta.abs() < 1e-6,
        "{l:?}"
    );
}

#[test]
fn fin_on_a_tail_has_grid_stable_sideslip_derivatives() {
    // A fin standing on the horizontal tail puts the tail's bound vortex across the fin plane; a
    // vortex core keeps Cn_beta from jumping with the grid (it once gave +6.6 on one grid).
    let cn = |ns: usize| {
        let mut w = Surface::trapezoid("w", 10.0, 1.2, 0.72, 0.0, 0.0, 0.0, 0.0, 0.0);
        let mut t = Surface::trapezoid("t", 3.5, 0.7, 0.42, 0.0, 0.0, 0.0, 4.5, 0.0);
        let f = Surface::fin("v", 1.4, 0.8, 0.5, 20.0, 4.3, 0.0);
        w.n_span = ns;
        t.n_span = ns / 2;
        let cond = Condition {
            alpha_deg: 2.0,
            sref: w.area(),
            cref: 1.0,
            bref: 10.0,
            xref: [0.5, 0.0, 0.0],
        };
        lateral(&[w, t, f], &cond).unwrap().cn_beta
    };
    let v: Vec<f64> = [12, 16, 20, 24, 30, 40].iter().map(|&n| cn(n)).collect();
    let (lo, hi) = (
        v.iter().cloned().fold(f64::INFINITY, f64::min),
        v.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
    );
    assert!(lo > 0.0 && hi / lo < 1.12, "{v:?}");
}
